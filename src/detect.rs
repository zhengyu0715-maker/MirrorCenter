use crate::config::Config;
use std::path::{Path, PathBuf};

/// Resolved locations of all third-party tools and bundled components.
#[derive(Debug, Clone, Default)]
pub struct ResolvedTools {
    pub scrcpy: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    pub hnscrcpy: Option<PathBuf>,
    pub hdc: Option<PathBuf>,
    pub iphone_link: Option<PathBuf>,
    /// hnscrcpy ships as an installer; setup exe found in hnscrcpy/ subfolder.
    pub hnscrcpy_setup: Option<PathBuf>,
    /// iPhone Link ships as an installer; setup exe found in iPhoneLink/ subfolder.
    pub iphone_link_setup: Option<PathBuf>,
    /// Bundled DDI files folder: <exe>/ddi
    pub ddi_dir: PathBuf,
    /// Deployed DDI location used by iPhone Link.
    pub ddi_deployed_dir: PathBuf,
}

pub const DDI_FILES: [&str; 5] = [
    "BuildManifest.plist",
    "Image.dmg",
    "Image.dmg.cryptex_info",
    "Image.dmg.root_hash",
    "Image.dmg.trustcache",
];

fn existing(p: &str) -> Option<PathBuf> {
    if p.trim().is_empty() {
        return None;
    }
    let path = PathBuf::from(p.trim());
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

fn first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.exists()).cloned()
}

fn program_files_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("ProgramFiles") {
        v.push(PathBuf::from(p));
    }
    if let Ok(p) = std::env::var("ProgramFiles(x86)") {
        v.push(PathBuf::from(p));
    }
    if let Ok(p) = std::env::var("LOCALAPPDATA") {
        v.push(PathBuf::from(p).join("Programs"));
    }
    v
}

/// Find a *setup*.exe inside a folder (case-insensitive).
pub fn find_setup(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".exe") && name.contains("setup") {
            return Some(entry.path());
        }
    }
    None
}

/// Find a runnable exe inside a folder whose name contains `needle`
/// (empty needle = any exe), excluding installers/uninstallers.
pub fn find_exe(dir: &Path, needle: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".exe") {
            continue;
        }
        if name.contains("setup") || name.contains("unins") || name.contains("install") {
            continue;
        }
        if needle.is_empty() || name.contains(&needle.to_lowercase()) {
            return Some(entry.path());
        }
    }
    None
}

/// Find any *.jar inside a folder.
/// Searches subdirectories too (up to 3 levels): the hnscrcpy
/// installer puts its jars under lib/, not next to hnscrcpy.exe.
/// Prefers the hosScrcpy jar — the install dir also bundles many
/// unrelated jars (javafx, logback, …) that must not be reported
/// as the hosScrcpy component.
pub fn find_jar(dir: &Path) -> Option<PathBuf> {
    find_file_recursive(dir, &|n| n.ends_with(".jar") && n.contains("hoscrcpy"), 3)
        .or_else(|| find_file_recursive(dir, &|n| n.ends_with(".jar") && n.contains("scrcpy"), 3))
        .or_else(|| find_file_recursive(dir, &|n| n.ends_with(".jar"), 3))
}

/// Find hdc.exe under a folder (the hnscrcpy installer puts it in a
/// `hdc\` subfolder, e.g. `hdc\windows-x64\hdc.exe`).
pub fn find_hdc(dir: &Path) -> Option<PathBuf> {
    find_file_recursive(dir, &|n| n == "hdc.exe", 3)
}

/// Depth-limited recursive file search. `pred` receives the
/// lower-cased file name. Returns the first match found.
fn find_file_recursive(dir: &Path, pred: &dyn Fn(&str) -> bool, depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if path.is_file() && pred(&name) {
            return Some(path);
        }
        if depth > 0 && path.is_dir() {
            subdirs.push(path);
        }
    }
    for sub in subdirs {
        if let Some(found) = find_file_recursive(&sub, pred, depth - 1) {
            return Some(found);
        }
    }
    None
}

/// Count how many of the required DDI files exist in a folder.
pub fn ddi_file_count(dir: &Path) -> usize {
    DDI_FILES.iter().filter(|f| dir.join(f).exists()).count()
}

pub fn ddi_deployed_dir() -> PathBuf {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    PathBuf::from(local)
        .join("iPhoneLink")
        .join("ddi")
        .join("Xcode_iOS_DDI_Cryptex")
}

pub fn resolve(cfg: &Config) -> ResolvedTools {
    let root = crate::util::exe_dir();
    let pf = program_files_dirs();

    // --- scrcpy (portable) ---
    let scrcpy = existing(&cfg.tools.scrcpy)
        .or_else(|| first_existing(&[root.join("scrcpy").join("scrcpy.exe")]));

    // --- adb ---
    let mut adb_candidates = vec![root.join("scrcpy").join("adb.exe")];
    if let Some(s) = &scrcpy {
        if let Some(dir) = s.parent() {
            adb_candidates.push(dir.join("adb.exe"));
        }
    }
    let adb = existing(&cfg.tools.adb).or_else(|| first_existing(&adb_candidates));

    // --- hnscrcpy (installer-based; portable exe if user extracted it) ---
    let mut hn_candidates = vec![root.join("hnscrcpy").join("hnscrcpy.exe")];
    for base in &pf {
        hn_candidates.push(base.join("hnscrcpy").join("hnscrcpy.exe"));
    }
    let hnscrcpy = existing(&cfg.tools.hnscrcpy).or_else(|| first_existing(&hn_candidates));
    let hnscrcpy_setup = find_setup(&root.join("hnscrcpy"));

    // --- hdc (ships with hnscrcpy; the installer puts it in a `hdc\`
    // subfolder, e.g. `hdc\windows-x64\hdc.exe`, not next to the exe) ---
    let mut hdc_candidates = vec![root.join("hnscrcpy").join("hdc.exe")];
    if let Some(h) = &hnscrcpy {
        if let Some(dir) = h.parent() {
            hdc_candidates.push(dir.join("hdc.exe"));
        }
    }
    for base in &pf {
        hdc_candidates.push(base.join("hnscrcpy").join("hdc.exe"));
    }
    let hdc = existing(&cfg.tools.hdc)
        .or_else(|| first_existing(&hdc_candidates))
        .or_else(|| {
            hnscrcpy
                .as_ref()
                .and_then(|h| h.parent().map(|d| d.to_path_buf()))
                .and_then(|d| find_hdc(&d))
        })
        .or_else(|| pf.iter().find_map(|base| find_hdc(&base.join("hnscrcpy"))))
        .or_else(|| find_hdc(&root.join("hnscrcpy")));

    // --- iPhone Link (installer-based) ---
    let iphone_link = existing(&cfg.tools.iphone_link)
        .or_else(|| find_exe(&root.join("iPhoneLink"), "iphone"))
        .or_else(|| {
            for base in &pf {
                for sub in ["iPhone Link", "iPhoneLink"] {
                    if let Some(exe) = find_exe(&base.join(sub), "iphone") {
                        return Some(exe);
                    }
                    if let Some(exe) = find_exe(&base.join(sub), "") {
                        return Some(exe);
                    }
                }
            }
            None
        });
    let iphone_link_setup = find_setup(&root.join("iPhoneLink"));

    ResolvedTools {
        scrcpy,
        adb,
        hnscrcpy,
        hdc,
        iphone_link,
        hnscrcpy_setup,
        iphone_link_setup,
        ddi_dir: root.join("ddi"),
        ddi_deployed_dir: ddi_deployed_dir(),
    }
}

/// Fill empty config entries from detected paths so they persist.
pub fn fill_config(cfg: &mut Config, tools: &ResolvedTools) {
    let fill = |slot: &mut String, found: &Option<PathBuf>| {
        if slot.trim().is_empty() {
            if let Some(p) = found {
                *slot = p.to_string_lossy().to_string();
            }
        }
    };
    fill(&mut cfg.tools.scrcpy, &tools.scrcpy);
    fill(&mut cfg.tools.adb, &tools.adb);
    fill(&mut cfg.tools.hnscrcpy, &tools.hnscrcpy);
    fill(&mut cfg.tools.hdc, &tools.hdc);
    fill(&mut cfg.tools.iphone_link, &tools.iphone_link);
}
