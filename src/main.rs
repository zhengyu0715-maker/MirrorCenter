#![windows_subsystem = "windows"]

slint::include_modules!();

mod components;
mod config;
mod detect;
mod devices;
mod install;
mod launch;
mod util;

use slint::{VecModel, Weak};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct AppState {
    config: config::Config,
    tools: detect::ResolvedTools,
    devices: Vec<devices::Device>,
    model_cache: HashMap<String, String>,
    /// Next step to run when the user presses 继续 after a failed
    /// deploy-all step (0 = hnscrcpy, 1 = Apple driver+codec,
    /// 2 = iPhone Link, 3 = DDI).
    deploy_next_step: usize,
}

type SharedState = Arc<Mutex<AppState>>;

fn to_device_item(d: &devices::Device) -> DeviceItem {
    DeviceItem {
        name: d.name.clone().into(),
        platform: d.platform.key().into(),
        platform_label: d.platform.label().into(),
        status: d.status.clone().into(),
        serial: d.serial.clone().into(),
        hint: d.hint.clone().into(),
        can_launch: d.can_launch,
    }
}

/// Pair component items into rows of two for the two-column grid.
fn to_rows(items: Vec<ComponentItem>) -> Vec<slint::ModelRc<ComponentItem>> {
    items
        .chunks(2)
        .map(|chunk| slint::ModelRc::from(Rc::new(VecModel::from(chunk.to_vec()))))
        .collect()
}

fn to_component_item(c: &components::ComponentStatus) -> ComponentItem {
    ComponentItem {
        id: c.id.into(),
        name: c.name.clone().into(),
        status: c.status.clone().into(),
        detail: c.detail.clone().into(),
        ready: c.ready,
        can_install: c.can_install,
        action_label: c.action_label.clone().into(),
    }
}

fn show_message(weak: &Weak<AppWindow>, msg: String) {
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = weak.upgrade() {
            app.set_message(msg.into());
            app.set_message_visible(true);
        }
    });
}

fn refresh_devices(weak: Weak<AppWindow>, state: SharedState, scanning: Arc<AtomicBool>, force: bool) {
    if scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    if force {
        let w = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(app) = w.upgrade() {
                app.set_scanning(true);
            }
        });
    }
    std::thread::spawn(move || {
        let (devices, changed) = {
            let mut st = state.lock().unwrap();
            let tools = st.tools.clone();
            let found = devices::detect_all(&tools, &mut st.model_cache);
            let old_sig: Vec<String> = st.devices.iter().map(|d| d.signature()).collect();
            let new_sig: Vec<String> = found.iter().map(|d| d.signature()).collect();
            let changed = old_sig != new_sig;
            st.devices = found.clone();
            (found, changed)
        };
        scanning.store(false, Ordering::SeqCst);
        if force || changed {
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(app) = weak.upgrade() {
                    let items: Vec<DeviceItem> = devices.iter().map(to_device_item).collect();
                    app.set_devices(Rc::new(VecModel::from(items)).into());
                    app.set_scanning(false);
                }
            });
        }
    });
}

fn refresh_components(weak: Weak<AppWindow>, state: SharedState) {
    std::thread::spawn(move || {
        let tools = {
            let st = state.lock().unwrap();
            st.tools.clone()
        };
        let list = components::check_all(&tools);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(app) = weak.upgrade() {
                // Split into platform groups for the grouped grid layout.
                let (mut android, mut harmony, mut apple) = (Vec::new(), Vec::new(), Vec::new());
                for c in &list {
                    let item = to_component_item(c);
                    match c.id {
                        "scrcpy" | "adb" => android.push(item),
                        "hnscrcpy" | "hdc" | "jar" => harmony.push(item),
                        _ => apple.push(item),
                    }
                }
                app.set_component_rows_android(Rc::new(VecModel::from(to_rows(android))).into());
                app.set_component_rows_harmony(Rc::new(VecModel::from(to_rows(harmony))).into());
                app.set_component_rows_apple(Rc::new(VecModel::from(to_rows(apple))).into());
            }
        });
    });
}

/// Re-resolve tool paths from current config, persist auto-filled paths,
/// then refresh the component list.
fn reresolve(state: &SharedState) {
    let mut st = state.lock().unwrap();
    st.tools = detect::resolve(&st.config);
    let tools = st.tools.clone();
    detect::fill_config(&mut st.config, &tools);
    st.config.save();
}

fn run_elevated_install(weak: Weak<AppWindow>, state: SharedState, flag: &'static str, done_msg: &'static str) {
    std::thread::spawn(move || {
        let result = util::run_self_elevated(flag);
        reresolve(&state);
        refresh_components(weak.clone(), state.clone());
        match result {
            Ok(0) => show_message(&weak, done_msg.to_string()),
            Ok(_) => show_message(
                &weak,
                "安装未完成（可能取消了授权或安装失败）。请查看组件状态，或手动运行安装包。".to_string(),
            ),
            Err(e) => show_message(&weak, e),
        }
    });
}

// --- One-click deploy-all ----------------------------------------------
// Runs, in order: hnscrcpy -> Apple driver+codec -> iPhone Link -> DDI.
// Steps whose component already shows 就绪 are skipped. On a step
// failure the sequence stops, keeps the failed step index so 继续
// resumes from there, and explains the failure (including the
// endpoint-security false-positive case: Tencent iOA quarantining
// the installer).

const DEPLOY_STEP_LABELS: [&str; 4] = ["hnscrcpy", "苹果驱动与解码器", "iPhone Link", "苹果 DDI 文件"];

const IOA_HINT: &str = "如果安装包被电脑安全软件（腾讯 iOA 等）拦截删除也会报这个错：请到 iOA 里找回文件、加入信任区，然后点「继续」从这一步恢复。";

fn set_deploy_state(weak: &Weak<AppWindow>, deploying: bool, can_continue: bool, status: String) {
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = weak.upgrade() {
            app.set_deploying(deploying);
            app.set_deploy_can_continue(can_continue);
            app.set_deploy_status(status.into());
        }
    });
}

/// Whether a deploy step's component already shows 就绪.
/// Expects fresh detection (call reresolve first).
fn step_ready(state: &SharedState, step: usize) -> bool {
    let st = state.lock().unwrap();
    match step {
        0 => st.tools.hnscrcpy.is_some(),
        1 => components::apple_driver_installed() && components::hevc_codec_installed(),
        2 => st.tools.iphone_link.is_some(),
        3 => detect::ddi_file_count(&st.tools.ddi_deployed_dir) == detect::DDI_FILES.len(),
        _ => true,
    }
}

/// Run one deploy step (reusing the existing per-step installers).
/// Success is judged by post-install detection, not only by the
/// installer exit code. Returns a user-facing reason on failure.
fn run_deploy_step(state: &SharedState, step: usize) -> Result<(), String> {
    match step {
        0 => {
            let setup = { state.lock().unwrap().tools.hnscrcpy_setup.clone() };
            let Some(setup) = setup else {
                return Err(
                    "未找到 hnscrcpy 安装包（hnscrcpy/ 文件夹），请把安装包放进去再点「继续」。".to_string(),
                );
            };
            let existed = setup.exists();
            let result = util::run_self_elevated("--install-hnscrcpy");
            reresolve(state);
            if step_ready(state, 0) {
                return Ok(());
            }
            if existed && !setup.exists() {
                return Err(
                    "安装过程中安装包文件消失了，很可能是被腾讯 iOA 等安全软件拦截删除。".to_string(),
                );
            }
            match result {
                Err(e) => Err(format!("安装程序启动失败：{e}")),
                Ok(_) => Err("安装后仍未找到 hnscrcpy。可能取消了管理员授权，或安装失败。".to_string()),
            }
        }
        1 => {
            let setup = { state.lock().unwrap().tools.iphone_link_setup.clone() };
            let existed = setup.as_ref().map(|p| p.exists()).unwrap_or(false);
            let result = util::run_self_elevated("--install-apple");
            reresolve(state);
            if step_ready(state, 1) {
                return Ok(());
            }
            if existed && setup.as_ref().map(|p| !p.exists()).unwrap_or(false) {
                return Err(
                    "安装过程中 iPhone Link 安装包文件消失了，很可能是被腾讯 iOA 等安全软件拦截删除。"
                        .to_string(),
                );
            }
            match result {
                Err(e) => Err(format!("安装程序启动失败：{e}")),
                Ok(_) => {
                    let mut missing = Vec::new();
                    if !components::apple_driver_installed() {
                        missing.push("苹果驱动");
                    }
                    if !components::hevc_codec_installed() {
                        missing.push("HEVC 解码器");
                    }
                    Err(format!(
                        "安装后仍未检测到：{}。可能取消了管理员授权，或安装失败。",
                        missing.join("、")
                    ))
                }
            }
        }
        2 => {
            let setup = { state.lock().unwrap().tools.iphone_link_setup.clone() };
            let Some(setup) = setup else {
                return Err(
                    "未找到 iPhone Link 安装包（iPhoneLink/ 文件夹），请把安装包放进去再点「继续」。"
                        .to_string(),
                );
            };
            let existed = setup.exists();
            let result = util::run_self_elevated("--install-iphone-link");
            reresolve(state);
            if step_ready(state, 2) {
                return Ok(());
            }
            if existed && !setup.exists() {
                return Err(
                    "安装过程中安装包文件消失了，很可能是被腾讯 iOA 等安全软件拦截删除。".to_string(),
                );
            }
            match result {
                Err(e) => Err(format!("安装程序启动失败：{e}")),
                Ok(_) => Err("安装后仍未找到 iPhone Link。可能取消了管理员授权，或安装失败。".to_string()),
            }
        }
        3 => {
            let tools = { state.lock().unwrap().tools.clone() };
            match components::deploy_ddi(&tools) {
                Ok(n) => {
                    reresolve(state);
                    if step_ready(state, 3) {
                        Ok(())
                    } else {
                        Err(format!("已拷贝 {n} 个文件，但部署目录仍不完整，请检查 ddi/ 文件夹。"))
                    }
                }
                Err(e) => Err(e),
            }
        }
        _ => Ok(()),
    }
}

fn run_deploy_sequence(weak: Weak<AppWindow>, state: SharedState, start: usize) {
    std::thread::spawn(move || {
        let total = DEPLOY_STEP_LABELS.len();
        set_deploy_state(&weak, true, false, "开始一键部署…".to_string());
        for step in start..total {
            let label = DEPLOY_STEP_LABELS[step];
            // Fresh detection before deciding to skip.
            reresolve(&state);
            refresh_components(weak.clone(), state.clone());
            if step_ready(&state, step) {
                set_deploy_state(
                    &weak,
                    true,
                    false,
                    format!("{label} 已就绪，跳过（{}/{}）", step + 1, total),
                );
                continue;
            }
            let doing = if step == 3 { "正在部署" } else { "正在安装" };
            let uac = if step == 3 {
                String::new()
            } else {
                "，请在弹出的管理员窗口点「是」".to_string()
            };
            set_deploy_state(
                &weak,
                true,
                false,
                format!("{doing} {label}（{}/{}){uac}…", step + 1, total),
            );
            match run_deploy_step(&state, step) {
                Ok(()) => {
                    reresolve(&state);
                    refresh_components(weak.clone(), state.clone());
                }
                Err(reason) => {
                    {
                        let mut st = state.lock().unwrap();
                        st.deploy_next_step = step;
                    }
                    set_deploy_state(
                        &weak,
                        false,
                        true,
                        format!("第 {} 步「{label}」失败：{reason} 点「继续」可从这一步恢复。", step + 1),
                    );
                    let mut msg = format!("一键部署在第 {} 步「{label}」停住了。\n原因：{reason}", step + 1);
                    if step != 3 {
                        msg.push_str("\n\n");
                        msg.push_str(IOA_HINT);
                    }
                    show_message(&weak, msg);
                    return;
                }
            }
        }
        set_deploy_state(&weak, false, false, "全部部署完成，请查看组件状态。".to_string());
        show_message(&weak, "一键部署完成，请查看组件状态。".to_string());
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Elevated helper modes (relaunched via UAC).
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--install-apple") {
        std::process::exit(install::run_install_apple());
    }
    if args.iter().any(|a| a == "--install-hnscrcpy") {
        std::process::exit(install::run_install_setup("hnscrcpy"));
    }
    if args.iter().any(|a| a == "--install-iphone-link") {
        std::process::exit(install::run_install_setup("iphone_link"));
    }

    let app = AppWindow::new()?;
    app.set_app_version(env!("CARGO_PKG_VERSION").into());

    let mut cfg = config::Config::load();
    let tools = detect::resolve(&cfg);
    detect::fill_config(&mut cfg, &tools);
    cfg.save();

    // Apply persisted theme (default dark).
    let is_dark = cfg.theme != "light";
    app.set_dark_theme(is_dark);
    app.global::<Theme>().set_dark(is_dark);

    app.set_scrcpy_path(cfg.tools.scrcpy.clone().into());
    app.set_adb_path(cfg.tools.adb.clone().into());
    app.set_hnscrcpy_path(cfg.tools.hnscrcpy.clone().into());
    app.set_hdc_path(cfg.tools.hdc.clone().into());
    app.set_iphone_link_path(cfg.tools.iphone_link.clone().into());
    app.set_show_scrcpy_console(cfg.show_scrcpy_console);

    let state: SharedState = Arc::new(Mutex::new(AppState {
        config: cfg,
        tools,
        devices: Vec::new(),
        model_cache: HashMap::new(),
        deploy_next_step: 0,
    }));
    let scanning = Arc::new(AtomicBool::new(false));

    // --- refresh devices ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        let scanning = scanning.clone();
        app.on_refresh_devices(move || {
            refresh_devices(weak.clone(), state.clone(), scanning.clone(), true);
        });
    }

    // --- refresh components ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_refresh_components(move || {
            reresolve(&state);
            refresh_components(weak.clone(), state.clone());
        });
    }

    // --- launch device ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_launch_device(move |idx| {
            let outcome = {
                let st = state.lock().unwrap();
                match st.devices.get(idx as usize) {
                    Some(device) => launch::launch_device(
                        &st.tools,
                        device,
                        st.config.show_scrcpy_console,
                    ),
                    None => Err("设备列表已变化，请刷新后重试。".to_string()),
                }
            };
            if let Err(e) = outcome {
                show_message(&weak, e);
            }
        });
    }

    // --- per-component install buttons ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_install_component(move |id| {
            match id.as_str() {
                "hnscrcpy" => run_elevated_install(
                    weak.clone(),
                    state.clone(),
                    "--install-hnscrcpy",
                    "hnscrcpy 安装完成，请查看组件状态。",
                ),
                "iphone_link" => run_elevated_install(
                    weak.clone(),
                    state.clone(),
                    "--install-iphone-link",
                    "iPhone Link 安装完成，请查看组件状态。",
                ),
                "ddi" => {
                    let weak = weak.clone();
                    let state = state.clone();
                    std::thread::spawn(move || {
                        let tools = {
                            let st = state.lock().unwrap();
                            st.tools.clone()
                        };
                        match components::deploy_ddi(&tools) {
                            Ok(n) => show_message(
                                &weak,
                                format!("DDI 已部署（{n} 个文件）到 iPhone Link 缓存目录。"),
                            ),
                            Err(e) => show_message(&weak, e),
                        }
                        refresh_components(weak.clone(), state.clone());
                    });
                }
                _ => {}
            }
        });
    }

    // --- one-click deploy all: hnscrcpy -> Apple driver+codec ->
    // iPhone Link -> DDI, skipping steps that are already ready ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_deploy_all(move || {
            {
                let mut st = state.lock().unwrap();
                st.deploy_next_step = 0;
            }
            run_deploy_sequence(weak.clone(), state.clone(), 0);
        });
    }
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_deploy_continue(move || {
            let start = { state.lock().unwrap().deploy_next_step };
            run_deploy_sequence(weak.clone(), state.clone(), start);
        });
    }

    // --- deploy DDI button ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_deploy_ddi(move || {
            let weak = weak.clone();
            let state = state.clone();
            std::thread::spawn(move || {
                let tools = {
                    let st = state.lock().unwrap();
                    st.tools.clone()
                };
                match components::deploy_ddi(&tools) {
                    Ok(n) => show_message(
                        &weak,
                        format!("DDI 已部署（{n} 个文件）到 iPhone Link 缓存目录。"),
                    ),
                    Err(e) => show_message(&weak, e),
                }
                refresh_components(weak.clone(), state.clone());
            });
        });
    }

    // --- browse for a tool path ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_browse_path(move |field| {
            let picked = rfd::FileDialog::new()
                .set_title("选择程序")
                .add_filter("可执行文件", &["exe"])
                .pick_file();
            let Some(path) = picked else {
                return;
            };
            let path_str = path.to_string_lossy().to_string();
            {
                let mut st = state.lock().unwrap();
                match field.as_str() {
                    "scrcpy" => st.config.tools.scrcpy = path_str.clone(),
                    "adb" => st.config.tools.adb = path_str.clone(),
                    "hnscrcpy" => st.config.tools.hnscrcpy = path_str.clone(),
                    "hdc" => st.config.tools.hdc = path_str.clone(),
                    "iphone_link" => st.config.tools.iphone_link = path_str.clone(),
                    _ => {}
                }
                st.config.save();
            }
            if let Some(app) = weak.upgrade() {
                match field.as_str() {
                    "scrcpy" => app.set_scrcpy_path(path_str.into()),
                    "adb" => app.set_adb_path(path_str.into()),
                    "hnscrcpy" => app.set_hnscrcpy_path(path_str.into()),
                    "hdc" => app.set_hdc_path(path_str.into()),
                    "iphone_link" => app.set_iphone_link_path(path_str.into()),
                    _ => {}
                }
            }
            reresolve(&state);
            refresh_components(weak.clone(), state.clone());
        });
    }

    // --- save settings ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_save_settings(move || {
            if let Some(app) = weak.upgrade() {
                let mut st = state.lock().unwrap();
                st.config.tools.scrcpy = app.get_scrcpy_path().to_string();
                st.config.tools.adb = app.get_adb_path().to_string();
                st.config.tools.hnscrcpy = app.get_hnscrcpy_path().to_string();
                st.config.tools.hdc = app.get_hdc_path().to_string();
                st.config.tools.iphone_link = app.get_iphone_link_path().to_string();
                st.config.show_scrcpy_console = app.get_show_scrcpy_console();
                st.config.save();
            }
            reresolve(&state);
            refresh_components(weak.clone(), state.clone());
            show_message(&weak, "设置已保存。".to_string());
        });
    }

    // --- dismiss message ---
    {
        let weak = app.as_weak();
        app.on_dismiss_message(move || {
            if let Some(app) = weak.upgrade() {
                app.set_message_visible(false);
            }
        });
    }

    // --- scrcpy console toggle: persist immediately ---
    {
        let state = state.clone();
        app.on_console_changed(move |show| {
            let mut st = state.lock().unwrap();
            st.config.show_scrcpy_console = show;
            st.config.save();
        });
    }

    // --- theme toggle: persist choice + restyle the title bar ---
    {
        let state = state.clone();
        app.on_theme_changed(move |dark| {
            {
                let mut st = state.lock().unwrap();
                st.config.theme = if dark { "dark".to_string() } else { "light".to_string() };
                st.config.save();
            }
            apply_title_bar_theme(dark);
        });
    }

    // Initial detection + periodic auto-refresh (plug/unplug).
    refresh_devices(app.as_weak(), state.clone(), scanning.clone(), true);
    refresh_components(app.as_weak(), state.clone());
    {
        let weak = app.as_weak();
        let state = state.clone();
        let scanning = scanning.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(3));
            refresh_devices(weak.clone(), state.clone(), scanning.clone(), false);
        });
    }

    // Match the native title bar to the theme once the window exists.
    slint::Timer::single_shot(Duration::from_millis(200), move || {
        apply_title_bar_theme(is_dark);
    });

    app.run()?;
    Ok(())
}

/// Make the Windows title bar follow the app theme via DWM:
/// immersive dark mode (attr 20) plus caption/border color (attrs 35/34,
/// Windows 11; harmlessly ignored where unsupported).
#[cfg(windows)]
fn apply_title_bar_theme(dark: bool) {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut c_void;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            attr: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    let title: Vec<u16> = "MirrorCenter\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if hwnd.is_null() {
        return;
    }
    let dark_mode: i32 = if dark { 1 } else { 0 };
    // COLORREF is 0x00BBGGRR: dark bg #0F1115, light bg #F5F6F8.
    let caption: u32 = if dark { 0x0015_110F } else { 0x00F8_F6F5 };
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, &dark_mode as *const i32 as *const c_void, 4);
        DwmSetWindowAttribute(hwnd, 35, &caption as *const u32 as *const c_void, 4);
        DwmSetWindowAttribute(hwnd, 34, &caption as *const u32 as *const c_void, 4);
    }
}

#[cfg(not(windows))]
fn apply_title_bar_theme(_dark: bool) {}
