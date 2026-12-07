use crate::detect::ResolvedTools;
use crate::devices::{Device, Platform};
use crate::util;

/// Launch the mirroring tool for a device. No device parameters are
/// passed (iPhone Link has no --udid flag; with several same-type
/// devices the user picks inside the app). `show_console` keeps
/// scrcpy's console window visible (for logs); by default hidden.
pub fn launch_device(tools: &ResolvedTools, device: &Device, show_console: bool) -> Result<(), String> {
    match device.platform {
        Platform::Android => {
            let Some(scrcpy) = &tools.scrcpy else {
                return Err("未找到 scrcpy，请到「设置」页指定 scrcpy.exe 路径（默认放在 scrcpy/ 文件夹）。".to_string());
            };
            // Point scrcpy at the bundled adb so closing scrcpy
            // never tears down the adb connection.
            let mut envs: Vec<(&str, &str)> = Vec::new();
            let adb_str;
            if let Some(adb) = &tools.adb {
                adb_str = adb.to_string_lossy().to_string();
                envs.push(("ADB", &adb_str));
            }
            util::spawn_detached(scrcpy, &[], &envs, !show_console)
        }
        Platform::HarmonyOS => {
            let Some(hnscrcpy) = &tools.hnscrcpy else {
                if tools.hnscrcpy_setup.is_some() {
                    return Err("hnscrcpy 尚未安装，请到「组件」页点「安装」。".to_string());
                }
                return Err("未找到 hnscrcpy，请到「设置」页指定 hnscrcpy.exe 路径，或把安装包放到 hnscrcpy/ 文件夹。".to_string());
            };
            util::spawn_detached(hnscrcpy, &[], &[], true)
        }
        Platform::IPhone => {
            let Some(link) = &tools.iphone_link else {
                if tools.iphone_link_setup.is_some() {
                    return Err("iPhone Link 尚未安装，请到「组件」页点「安装」。".to_string());
                }
                return Err("未找到 iPhone Link，请到「设置」页指定其程序路径，或把安装包放到 iPhoneLink/ 文件夹。".to_string());
            };
            util::spawn_detached(link, &[], &[], true)
        }
    }
}
