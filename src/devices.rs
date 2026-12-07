//! USB device list, classified by vendor ID only.
//!
//! The launcher does not judge whether a device can mirror — no
//! trust / Developer Mode / lock-screen / authorization checks.
//! It only lists what is plugged in and opens the matching app;
//! the app itself reports its own errors.
//!
//! Classification: Apple VID 0x05AC -> iPhone Link,
//! Huawei VID 0x12D1 -> hnscrcpy, everything else -> scrcpy.
//! One entry per physical phone: PnP lists one row per USB
//! interface, so rows are grouped by VID+PID.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Android,
    HarmonyOS,
    IPhone,
}

impl Platform {
    pub fn key(&self) -> &'static str {
        match self {
            Platform::Android => "Android",
            Platform::HarmonyOS => "HarmonyOS",
            Platform::IPhone => "iPhone",
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            Platform::Android => "安卓",
            Platform::HarmonyOS => "鸿蒙",
            Platform::IPhone => "iPhone",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Device {
    pub name: String,
    pub platform: Platform,
    /// "VID:PID" of the physical phone; used only to spot list changes.
    pub serial: String,
}

impl Device {
    /// Signature used to detect list changes for auto-refresh.
    pub fn signature(&self) -> String {
        format!("{}|{}|{}", self.platform.key(), self.serial, self.name)
    }
}

/// PnP classes that are never phones (hubs/controllers, input
/// devices, Bluetooth, cameras, audio). Everything else with a
/// `USB\VID_...` instance id is treated as a phone.
const EXCLUDED_CLASSES: [&str; 6] = ["USB", "HIDClass", "Bluetooth", "MEDIA", "Camera", "Image"];

/// Words in a friendly name that mark a generic interface row
/// (ADB interface, MTP, modem, ...) rather than the phone itself.
const GENERIC_NAME_WORDS: [&str; 7] = [
    "interface",
    "adb",
    "composite",
    "mtp",
    "modem",
    "driver",
    "mobile device",
];

fn is_generic_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    GENERIC_NAME_WORDS.iter().any(|w| lower.contains(w))
}

/// One PnP row: (friendly name, instance id, class).
fn parse_pnp_line(line: &str) -> Option<(String, String, String)> {
    let mut parts = line.split('\t');
    let name = parts.next()?.trim().to_string();
    let instance = parts.next()?.trim().to_string();
    let class = parts.next().unwrap_or("").trim().to_string();
    if instance.is_empty() {
        return None;
    }
    Some((name, instance, class))
}

/// Extract the VID (hex) from a `USB\VID_XXXX&PID_YYYY...` instance id.
fn parse_vid_pid(instance: &str) -> Option<(u16, u16)> {
    let upper = instance.to_uppercase();
    let rest = upper.strip_prefix("USB\\VID_")?;
    let (vid_hex, rest) = rest.split_once("&PID_")?;
    let pid_hex = rest.split('&').next().unwrap_or(rest);
    let vid = u16::from_str_radix(vid_hex, 16).ok()?;
    let pid = u16::from_str_radix(pid_hex, 16).ok()?;
    Some((vid, pid))
}

/// Detect all connected phones by USB vendor ID only.
pub fn detect_all() -> Vec<Device> {
    let script = "Get-PnpDevice -PresentOnly | ForEach-Object { $_.FriendlyName + \"`t\" + $_.InstanceId + \"`t\" + $_.Class }";
    let Some(out) = crate::util::run_powershell(script) else {
        return Vec::new();
    };

    // Group PnP rows by VID+PID (one physical phone, many interfaces).
    let mut groups: HashMap<(u16, u16), Vec<String>> = HashMap::new();
    for line in out.lines() {
        let Some((name, instance, class)) = parse_pnp_line(line) else {
            continue;
        };
        if EXCLUDED_CLASSES
            .iter()
            .any(|c| c.eq_ignore_ascii_case(&class))
        {
            continue;
        }
        let Some((vid, pid)) = parse_vid_pid(&instance) else {
            continue;
        };
        groups.entry((vid, pid)).or_default().push(name);
    }

    let mut devices = Vec::new();
    for ((vid, pid), names) in groups {
        let platform = match vid {
            0x05AC => Platform::IPhone,
            0x12D1 => Platform::HarmonyOS,
            _ => Platform::Android,
        };
        // Pick the most phone-like name: prefer iPhone/iPad for Apple,
        // otherwise prefer a name that is not a generic interface row.
        let mut name = String::new();
        if platform == Platform::IPhone {
            if let Some(n) = names
                .iter()
                .find(|n| n.contains("iPhone") || n.contains("iPad"))
            {
                name = n.clone();
            }
        }
        if name.is_empty() {
            if let Some(n) = names.iter().find(|n| !n.is_empty() && !is_generic_name(n)) {
                name = n.clone();
            }
        }
        if name.is_empty() {
            if let Some(n) = names.iter().find(|n| !n.is_empty()) {
                name = n.clone();
            }
        }
        if name.is_empty() {
            name = match platform {
                Platform::Android => format!("安卓设备 {vid:04X}:{pid:04X}"),
                Platform::HarmonyOS => format!("鸿蒙设备 {vid:04X}:{pid:04X}"),
                Platform::IPhone => format!("iPhone {vid:04X}:{pid:04X}"),
            };
        }
        devices.push(Device {
            name,
            platform,
            serial: format!("{vid:04X}:{pid:04X}"),
        });
    }

    devices.sort_by(|a, b| a.platform.key().cmp(b.platform.key()).then(a.name.cmp(&b.name)));
    devices
}
