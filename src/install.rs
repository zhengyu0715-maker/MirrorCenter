//! Elevated install helpers. These run when MirrorCenter is relaunched
//! with an install flag (via UAC), so the process already has admin rights.

use crate::detect;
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
    // iPhone Link is Inno Setup (/VERYSILENT). Try both styles:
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
