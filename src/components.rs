//! Component list: one row per app, judged by a single rule —
//! the exe file exists. No deep readiness checks (no hdc, no JAR,
//! no HEVC, no driver service): the apps manage their own
//! dependencies, and report their own errors when launched.

use crate::detect::{self, ResolvedTools, DDI_FILES};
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

fn installed(id: &'static str, name: &str, path: &PathBuf) -> ComponentStatus {
    ComponentStatus {
        id,
        name: name.to_string(),
        status: "已安装".to_string(),
        detail: path.to_string_lossy().to_string(),
        ready: true,
        can_install: false,
        action_label: String::new(),
    }
}

fn not_installed(id: &'static str, name: &str, detail: &str) -> ComponentStatus {
    ComponentStatus {
        id,
        name: name.to_string(),
        status: "未安装".to_string(),
        detail: detail.to_string(),
        ready: false,
        can_install: false,
        action_label: String::new(),
    }
}

fn installable(id: &'static str, name: &str, setup: &PathBuf) -> ComponentStatus {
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

/// Build the component status list: scrcpy, hnscrcpy, iPhone Link, DDI.
pub fn check_all(tools: &ResolvedTools) -> Vec<ComponentStatus> {
    let mut list = Vec::new();

    // scrcpy (portable, no installer)
    match &tools.scrcpy {
        Some(p) => list.push(installed("scrcpy", "scrcpy（安卓投屏）", p)),
        None => list.push(not_installed(
            "scrcpy",
            "scrcpy（安卓投屏）",
            "未找到 scrcpy.exe（默认位置 scrcpy/scrcpy.exe），请放入或到「设置」页指定路径",
        )),
    }

    // hnscrcpy
    match (&tools.hnscrcpy, &tools.hnscrcpy_setup) {
        (Some(p), _) => list.push(installed("hnscrcpy", "hnscrcpy（鸿蒙投屏）", p)),
        (None, Some(setup)) => list.push(installable("hnscrcpy", "hnscrcpy（鸿蒙投屏）", setup)),
        (None, None) => list.push(not_installed(
            "hnscrcpy",
            "hnscrcpy（鸿蒙投屏）",
            "未找到 hnscrcpy，请把其安装包放到 hnscrcpy/ 文件夹，或到「设置」页指定路径",
        )),
    }

    // iPhone Link
    match (&tools.iphone_link, &tools.iphone_link_setup) {
        (Some(p), _) => list.push(installed("iphone_link", "iPhone Link（苹果投屏）", p)),
        (None, Some(setup)) => {
            list.push(installable("iphone_link", "iPhone Link（苹果投屏）", setup))
        }
        (None, None) => list.push(not_installed(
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
        list.push(installed("ddi", "苹果 DDI 文件", &tools.ddi_deployed_dir));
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
        list.push(not_installed(
            "ddi",
            "苹果 DDI 文件",
            "未找到 DDI 文件，请把 5 个 DDI 文件放到程序目录旁的 ddi/ 文件夹",
        ));
    }

    list
}

/// Copy the 5 bundled DDI files to the iPhone Link cache directory.
/// Success = all 5 files exist afterwards. No version matching,
/// no BuildManifest parsing — just a plain file copy.
pub fn deploy_ddi(tools: &ResolvedTools) -> Result<usize, String> {
    if !tools.ddi_dir.is_dir() {
        return Err(
            "程序目录旁没有 ddi/ 文件夹，未找到 DDI 文件，无法部署。".to_string(),
        );
    }
    let missing: Vec<&str> = DDI_FILES
        .iter()
        .copied()
        .filter(|f| !tools.ddi_dir.join(f).is_file())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "ddi/ 文件夹里缺少 DDI 文件：{}，无法部署。",
            missing.join("、")
        ));
    }
    std::fs::create_dir_all(&tools.ddi_deployed_dir)
        .map_err(|e| format!("创建目标目录失败：{e}"))?;
    for file in DDI_FILES {
        std::fs::copy(tools.ddi_dir.join(file), tools.ddi_deployed_dir.join(file))
            .map_err(|e| format!("拷贝 {file} 失败：{e}"))?;
    }
    if detect::ddi_file_count(&tools.ddi_deployed_dir) != DDI_FILES.len() {
        return Err("拷贝后部署目录仍不完整，请检查目标目录权限。".to_string());
    }
    Ok(DDI_FILES.len())
}
