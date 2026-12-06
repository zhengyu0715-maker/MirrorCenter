use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Directory containing the running exe (portable layout root).
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn base_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Run a command hidden, return stdout as String (lossy UTF-8).
pub fn run_hidden(program: &str, args: &[&str]) -> Option<String> {
    let out = base_command(program).args(args).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Run a command hidden with a specific working directory.
pub fn run_hidden_in(program: &std::path::Path, args: &[&str], cwd: Option<&std::path::Path>) -> Option<String> {
    let mut cmd = base_command(&program.to_string_lossy());
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let out = cmd.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Run a command hidden, return exit status.
pub fn run_hidden_status(program: &str, args: &[&str]) -> Option<ExitStatus> {
    base_command(program).args(args).status().ok()
}

/// Run a PowerShell script snippet hidden, return stdout.
pub fn run_powershell(script: &str) -> Option<String> {
    run_hidden(
        "powershell",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script],
    )
}

/// Run this same exe elevated (UAC) with the given flag and wait for it.
/// Used for install actions that need administrator rights.
pub fn run_self_elevated(flag: &str) -> Result<i32, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法定位自身程序：{e}"))?;
    let script = format!(
        "$p = Start-Process -FilePath '{}' -ArgumentList '{}' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
        exe.display(),
        flag
    );
    match run_hidden_status(
        "powershell",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script],
    ) {
        Some(status) => Ok(status.code().unwrap_or(-1)),
        None => Err("无法启动管理员进程（可能取消了 UAC 授权）".to_string()),
    }
}

/// Spawn a program detached (does not wait). When `no_window` is set,
/// console-subsystem programs (e.g. scrcpy) start without a console
/// window via CREATE_NO_WINDOW.
pub fn spawn_detached(program: &std::path::Path, args: &[&str], envs: &[(&str, &str)], no_window: bool) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    if no_window {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = no_window;
    for (k, v) in envs {
        cmd.env(k, v);
    }
    if let Some(dir) = program.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("启动失败：{e}"))
}
