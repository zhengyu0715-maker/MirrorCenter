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
        .map(|chunk| Rc::new(VecModel::from(chunk.to_vec())) as slint::ModelRc<ComponentItem>)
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

    // --- one-click Apple driver + codec install ---
    {
        let weak = app.as_weak();
        let state = state.clone();
        app.on_install_apple(move || {
            run_elevated_install(
                weak.clone(),
                state.clone(),
                "--install-apple",
                "苹果驱动与解码器安装完成，请查看组件状态。",
            );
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
