use crate::detect::{self, ResolvedTools, DDI_FILES};
use crate::util;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ComponentStatus {
    pub id: &'static str,
    pub name: String,
    pub status: String,
    pub detail: String,
    pub ready: bool,
    pub can_install: bool,
    pub action_label: String,
}

fn ready(id: &'static str, name: &str, path: &PathBuf) -> ComponentStatus {
    ComponentStatus {
        id,
        name: name.to_string(),
        status: "就绪".to_string(),
        detail: path.to_string_lossy().to_string(),
        ready: true,
        can_install: false,
        action_label: String::new(),
    }
}

fn missing(id: &'static str, name: &str, detail: &str) -> ComponentStatus {
    ComponentStatus {
        id,
        name: name.to_string(),
        status: "缺失".to_string(),
        detail: detail.to_string(),
        ready: false,
        can_install: false,
        action_label: String::new(),
    }
}

fn not_installed(id: &'static str, name: &str, setup: &PathBuf) -> ComponentStatus {
    ComponentStatus {
        id,
        name: name.to_string(),
        status: "未安装（有安装包）".to_string(),
        detail: format!("安装包：{}", setup.to_string_lossy()),
        ready: false,
        can_install: true,
        action_label: "安装".to_string(),
    }
}

/// Check whether the Apple Mobile Device Service is installed.
pub fn apple_driver_installed() -> bool {
    match util::run_hidden_status("sc", &["query", "Apple Mobile Device Service"]) {
        Some(status) => status.success(),
        None => false,
    }
}

/// Check whether the Microsoft HEVC Video Extension Appx package exists.
pub fn hevc_codec_installed() -> bool {
    let script = "Get-AppxPackage -Name Microsoft.HEVCVideoExtension | ForEach-Object { $_.Name }";
    match util::run_powershell(script) {
        Some(out) => out.contains("HEVCVideoExtension"),
        None => false,
    }
}

/// Build the full component status list.
pub fn check_all(tools: &ResolvedTools) -> Vec<ComponentStatus> {
    let root = util::exe_dir();
    let mut list = Vec::new();

    // scrcpy
    match &tools.scrcpy {
        Some(p) => list.push(ready("scrcpy", "scrcpy（安卓投屏）", p)),
        None => list.push(missing(
            "scrcpy",
            "scrcpy（安卓投屏）",
            "未找到 scrcpy.exe（默认位置 scrcpy/scrcpy.exe），请放入或到「设置」页指定路径",
        )),
    }

    // adb
    match &tools.adb {
        Some(p) => list.push(ready("adb", "adb（安卓调试）", p)),
        None => list.push(missing(
            "adb",
            "adb（安卓调试）",
            "未找到 adb.exe（默认位置 scrcpy/adb.exe），请放入或到「设置」页指定路径",
        )),
    }

    // hnscrcpy
    match (&tools.hnscrcpy, &tools.hnscrcpy_setup) {
        (Some(p), _) => list.push(ready("hnscrcpy", "hnscrcpy（鸿蒙投屏）", p)),
        (None, Some(setup)) => list.push(not_installed("hnscrcpy", "hnscrcpy（鸿蒙投屏）", setup)),
        (None, None) => list.push(missing(
            "hnscrcpy",
            "hnscrcpy（鸿蒙投屏）",
            "未找到 hnscrcpy，请把其安装包放到 hnscrcpy/ 文件夹，或到「设置」页指定路径",
        )),
    }

    // hdc
    match &tools.hdc {
        Some(p) => list.push(ready("hdc", "hdc（鸿蒙调试）", p)),
        None => list.push(missing(
            "hdc",
            "hdc（鸿蒙调试）",
            "未找到 hdc.exe（随 hnscrcpy 一起安装，在其安装目录的 hdc 文件夹下），或到「设置」页指定路径",
        )),
    }

    // hosScrcpy jar
    let jar = detect::find_jar(&root.join("hnscrcpy")).or_else(|| {
        tools
            .hnscrcpy
            .as_ref()
            .and_then(|h| h.parent().map(|d| d.to_path_buf()))
            .and_then(|d| detect::find_jar(&d))
    });
    match jar {
        Some(p) => list.push(ready("jar", "hosScrcpy JAR", &p)),
        None => list.push(missing(
            "jar",
            "hosScrcpy JAR",
            "未找到 JAR（随 hnscrcpy 安装包提供，安装后在其安装目录的 lib 文件夹下）",
        )),
    }

    // iPhone Link
    match (&tools.iphone_link, &tools.iphone_link_setup) {
        (Some(p), _) => list.push(ready("iphone_link", "iPhone Link（苹果投屏）", p)),
        (None, Some(setup)) => {
            list.push(not_installed("iphone_link", "iPhone Link（苹果投屏）", setup))
        }
        (None, None) => list.push(missing(
            "iphone_link",
            "iPhone Link（苹果投屏）",
            "未找到 iPhone Link，请把其安装包放到 iPhoneLink/ 文件夹，或到「设置」页指定路径",
        )),
    }

    // DDI files
    let deployed_count = detect::ddi_file_count(&tools.ddi_deployed_dir);
    let local_count = detect::ddi_file_count(&tools.ddi_dir);
    let total = DDI_FILES.len();
    if deployed_count == total {
        list.push(ready("ddi", "苹果 DDI 文件", &tools.ddi_deployed_dir));
    } else if local_count == total {
        list.push(ComponentStatus {
            id: "ddi",
            name: "苹果 DDI 文件".to_string(),
            status: "待部署".to_string(),
            detail: "文件已就绪，点「部署」拷贝到 iPhone Link 缓存目录".to_string(),
            ready: false,
            can_install: true,
            action_label: "部署".to_string(),
        });
    } else {
        list.push(missing(
            "ddi",
            "苹果 DDI 文件",
            &format!(
                "DDI 文件不完整（本地 {local_count}/{total}，已部署 {deployed_count}/{total}），请把 5 个 DDI 文件放到 ddi/ 文件夹"
            ),
        ));
    }

    // Apple driver
    if apple_driver_installed() {
        list.push(ComponentStatus {
            id: "apple_driver",
            name: "苹果 USB 驱动".to_string(),
            status: "就绪".to_string(),
            detail: "Apple Mobile Device Service 已安装".to_string(),
            ready: true,
            can_install: false,
            action_label: String::new(),
        });
    } else {
        list.push(missing(
            "apple_driver",
            "苹果 USB 驱动",
            "未检测到苹果驱动，点上方「一键部署全部」",
        ));
    }

    // HEVC codec
    if hevc_codec_installed() {
        list.push(ComponentStatus {
            id: "hevc",
            name: "HEVC 解码器".to_string(),
            status: "就绪".to_string(),
            detail: "Microsoft.HEVCVideoExtension 已安装".to_string(),
            ready: true,
            can_install: false,
            action_label: String::new(),
        });
    } else {
        list.push(missing(
            "hevc",
            "HEVC 解码器",
            "未检测到 HEVC 解码器，点上方「一键部署全部」",
        ));
    }

    list
}

/// Deploy bundled DDI files to the iPhone Link cache directory.
/// Returns number of files copied.
pub fn deploy_ddi(tools: &ResolvedTools) -> Result<usize, String> {
    if detect::ddi_file_count(&tools.ddi_dir) == 0 {
        return Err("ddi/ 文件夹里没有 DDI 文件，无法部署。".to_string());
    }
    std::fs::create_dir_all(&tools.ddi_deployed_dir)
        .map_err(|e| format!("创建目标目录失败：{e}"))?;
    let mut copied = 0usize;
    let entries = std::fs::read_dir(&tools.ddi_dir).map_err(|e| format!("读取 ddi/ 失败：{e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let dest = tools.ddi_deployed_dir.join(entry.file_name());
            std::fs::copy(&path, &dest).map_err(|e| format!("拷贝 {} 失败：{e}", path.display()))?;
            copied += 1;
        }
    }
    Ok(copied)
}
