//! Elevated install helpers. These run when MirrorCenter is relaunched
//! with an install flag (via UAC), so the process already has admin rights.

use crate::detect;
use crate::util;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn run_and_wait(program: &Path, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = program.parent() {
        cmd.current_dir(dir);
    }
    match cmd.status() {
        Ok(status) => status.success(),
        Err(_) => false,
    }
}

fn run_and_wait_str(program: &str, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cmd.status() {
        Ok(status) => status.success(),
        Err(_) => false,
    }
}

/// Install every .inf driver found in <exe>/drivers via pnputil.
fn install_inf_drivers(root: &Path) -> bool {
    let dir = root.join("drivers");
    let mut ok = true;
    let mut any = false;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".inf") {
                any = true;
                if !run_and_wait_str(
                    "pnputil",
                    &["/add-driver", &path.to_string_lossy(), "/install"],
                ) {
                    ok = false;
                }
            }
        }
    }
    !any || ok
}

/// Install every .appx/.msix package found in <exe>/codecs.
fn install_appx_packages(root: &Path) -> bool {
    let dir = root.join("codecs");
    let mut ok = true;
    let mut any = false;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".appx") || name.ends_with(".msix") || name.ends_with(".appxbundle") {
                any = true;
                let script = format!("Add-AppxPackage -Path '{}'", path.display());
                if !run_and_wait_str(
                    "powershell",
                    &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script],
                ) {
                    ok = false;
                }
            }
        }
    }
    !any || ok
}

/// Run an installer silently if possible; fall back to its UI.
/// `silent_args` are tried first; if the process fails, retry without args.
fn run_installer(setup: &Path, silent_args: &[&str]) -> bool {
    if run_and_wait(setup, silent_args) {
        return true;
    }
    // Fallback: launch the installer UI (still elevated).
    run_and_wait(setup, &[])
}

/// --install-apple: install Apple USB driver + HEVC codec.
/// Sources (any that exist): drivers/*.inf, codecs/*.appx,
/// and the bundled iPhone Link Setup.exe (which carries driver+codec).
pub fn run_install_apple() -> i32 {
    let root = util::exe_dir();
    let mut ok = true;

    if !install_inf_drivers(&root) {
        ok = false;
    }
    if !install_appx_packages(&root) {
        ok = false;
    }

    // iPhone Link setup bundles the Apple driver and HEVC codec.
    let cfg = crate::config::Config::load();
    let tools = detect::resolve(&cfg);
    if let Some(setup) = &tools.iphone_link_setup {
        // Inno Setup silent flags (most common for this class of installer);
        // run_installer falls back to the UI if these fail.
        if !run_installer(setup, &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]) {
            ok = false;
        }
    }

    if ok {
        0
    } else {
        1
    }
}

/// --install-hnscrcpy / --install-iphone-link: run the bundled setup.
pub fn run_install_setup(kind: &str) -> i32 {
    let cfg = crate::config::Config::load();
    let tools = detect::resolve(&cfg);
    let setup: Option<PathBuf> = match kind {
        "hnscrcpy" => tools.hnscrcpy_setup.clone(),
        "iphone_link" => tools.iphone_link_setup.clone(),
        _ => None,
    };
    let Some(setup) = setup else {
        return 2;
    };
    // hnscrcpy uses a jpackage/WiX-style installer (/quiet);
    // iPhone Link likely Inno Setup (/VERYSILENT). Try both styles:
    // first the kind-specific one, then the other, then UI fallback
    // inside run_installer.
    let (first, second): (&[&str], &[&str]) = if kind == "hnscrcpy" {
        (&["/quiet", "/norestart"], &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
    } else {
        (&["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"], &["/quiet", "/norestart"])
    };
    if run_and_wait(&setup, first) {
        return 0;
    }
    if run_and_wait(&setup, second) {
        return 0;
    }
    if run_and_wait(&setup, &[]) {
        return 0;
    }
    1
}
