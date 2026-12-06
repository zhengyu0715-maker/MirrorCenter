use crate::detect::ResolvedTools;
use crate::util;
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
    pub status: String,
    pub serial: String,
    pub hint: String,
    pub can_launch: bool,
}

impl Device {
    /// Signature used to detect list changes for auto-refresh.
    pub fn signature(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.platform.key(),
            self.serial,
            self.status,
            self.name
        )
    }
}

/// Detect all connected devices. `model_cache` avoids re-querying
/// device model names on every poll.
pub fn detect_all(tools: &ResolvedTools, model_cache: &mut HashMap<String, String>) -> Vec<Device> {
    let mut devices = Vec::new();
    devices.extend(detect_android(tools, model_cache));
    devices.extend(detect_harmony(tools, model_cache));
    devices.extend(detect_iphone());
    devices
}

fn detect_android(tools: &ResolvedTools, model_cache: &mut HashMap<String, String>) -> Vec<Device> {
    let mut result = Vec::new();
    let Some(adb) = &tools.adb else {
        return result;
    };
    let Some(out) = util::run_hidden_in(adb, &["devices", "-l"], None) else {
        return result;
    };
    for line in out.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("List of devices") || line.starts_with('*') {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            continue;
        }
        let serial = tokens[0].to_string();
        let state = tokens[1];
        let mut model = String::new();
        for tok in &tokens[2..] {
            if let Some(m) = tok.strip_prefix("model:") {
                model = m.replace('_', " ");
            }
        }
        let (status, hint, can_launch) = match state {
            "device" => ("已连接".to_string(), String::new(), true),
            "unauthorized" => (
                "未授权".to_string(),
                "请在手机上点「允许 USB 调试」".to_string(),
                false,
            ),
            "offline" => (
                "离线".to_string(),
                "设备离线，请重新插拔 USB 线".to_string(),
                false,
            ),
            other => (other.to_string(), String::new(), false),
        };
        // Best-effort friendly model name via getprop (cached per serial).
        if state == "device" {
            if let Some(cached) = model_cache.get(&serial) {
                if !cached.is_empty() {
                    model = cached.clone();
                }
            } else if let Some(m) = util::run_hidden_in(
                adb,
                &["-s", &serial, "shell", "getprop", "ro.product.model"],
                None,
            ) {
                let m = m.trim().to_string();
                if !m.is_empty() {
                    model_cache.insert(serial.clone(), m.clone());
                    model = m;
                }
            }
        }
        let name = if model.is_empty() {
            format!("安卓设备 {serial}")
        } else {
            model
        };
        result.push(Device {
            name,
            platform: Platform::Android,
            status,
            serial,
            hint,
            can_launch,
        });
    }
    result
}

fn detect_harmony(tools: &ResolvedTools, model_cache: &mut HashMap<String, String>) -> Vec<Device> {
    let mut result = Vec::new();
    let Some(hdc) = &tools.hdc else {
        return result;
    };
    let Some(out) = util::run_hidden_in(hdc, &["list", "targets"], None) else {
        return result;
    };
    for line in out.lines() {
        let id = line.trim();
        if id.is_empty() || id.contains("Empty") || id.contains(' ') {
            continue;
        }
        let lower = id.to_lowercase();
        if lower.contains("failed") || lower.contains("error") {
            continue;
        }
        let serial = id.to_string();
        let mut name = String::new();
        if let Some(cached) = model_cache.get(&serial) {
            name = cached.clone();
        } else if let Some(m) = util::run_hidden_in(
            hdc,
            &["-t", &serial, "shell", "param", "get", "const.product.model"],
            None,
        ) {
            let m = m.trim().to_string();
            if !m.is_empty() && !m.to_lowercase().contains("error") {
                model_cache.insert(serial.clone(), m.clone());
                name = m;
            }
        }
        if name.is_empty() {
            name = format!("鸿蒙设备 {serial}");
        }
        result.push(Device {
            name,
            platform: Platform::HarmonyOS,
            status: "已连接".to_string(),
            serial,
            hint: String::new(),
            can_launch: true,
        });
    }
    result
}

/// iPhone/iPad detection via PnP device enumeration (Apple VID 0x05AC).
/// Best effort: uses Get-PnpDevice through PowerShell.
fn detect_iphone() -> Vec<Device> {
    let mut result = Vec::new();
    let script = "Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match 'VID_05AC' } | ForEach-Object { $_.FriendlyName }";
    let Some(out) = util::run_powershell(script) else {
        return result;
    };
    let mut names: Vec<String> = Vec::new();
    for line in out.lines() {
        let n = line.trim();
        if n.is_empty() {
            continue;
        }
        if !names.iter().any(|x| x == n) {
            names.push(n.to_string());
        }
    }
    // Prefer names that look like the phone itself.
    let preferred: Vec<&String> = names
        .iter()
        .filter(|n| n.contains("iPhone") || n.contains("iPad"))
        .collect();
    let chosen: Vec<String> = if preferred.is_empty() {
        names
    } else {
        preferred.into_iter().cloned().collect()
    };
    for name in chosen {
        result.push(Device {
            name,
            platform: Platform::IPhone,
            status: "已连接".to_string(),
            serial: String::new(),
            hint: "DDI 需先在有网电脑装入手机；手机重启后需重装".to_string(),
            can_launch: true,
        });
    }
    result
}
