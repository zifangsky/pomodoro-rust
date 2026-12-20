#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, Wry};
use tauri_plugin_notification::NotificationExt;

#[cfg(windows)]
use winreg::enums::*;
#[cfg(windows)]
use winreg::RegKey;

const APP_TITLE: &str = "番茄钟";
const TOPMOST_INTERVAL_MS: u64 = 2500;
const STATE_FILE: &str = "window-state.json";
const LOG_FILE: &str = "app.log";
const READY_FILE: &str = "renderer-ready.json";

#[derive(Serialize, Deserialize, Clone, Debug)]
struct WindowState {
    x: Option<i32>,
    y: Option<i32>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default = "default_true")]
    always_on_top: bool,
}

fn default_true() -> bool {
    true
}

struct AppState {
    always_on_top: AtomicBool,
    renderer_ready: AtomicBool,
    tray: Mutex<Option<TrayIcon<Wry>>>,
    always_on_top_item: Mutex<Option<CheckMenuItem<Wry>>>,
    autostart_item: Mutex<Option<CheckMenuItem<Wry>>>,
    save_tx: Mutex<Option<Sender<()>>>,
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn app_data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("Pomodoro"))
}

fn log_line(app: &AppHandle, message: &str) {
    let dir = app_data_dir(app);
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(LOG_FILE);
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 256 * 1024 {
            let _ = fs::remove_file(&path);
        }
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{}  {}", now_ms(), message);
    }
}

fn read_window_state(app: &AppHandle) -> WindowState {
    let path = app_data_dir(app).join(STATE_FILE);
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<WindowState>(&raw).ok())
        .unwrap_or(WindowState {
            x: None,
            y: None,
            width: None,
            height: None,
            always_on_top: true,
        })
}

fn write_window_state(app: &AppHandle, state: &WindowState) {
    let dir = app_data_dir(app);
    let _ = fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = fs::write(dir.join(STATE_FILE), json);
    }
}

fn save_window_state(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return; };
    let Ok(pos) = window.outer_position() else { return; };
    let Ok(size) = window.outer_size() else { return; };
    let always_on_top = app
        .try_state::<AppState>()
        .map(|state| state.always_on_top.load(Ordering::Relaxed))
        .unwrap_or(true);
    let state = WindowState {
        x: Some(pos.x),
        y: Some(pos.y),
        width: Some(size.width),
        height: Some(size.height),
        always_on_top,
    };
    write_window_state(app, &state);
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct POINT {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct RECT {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    pub struct MONITORINFO {
        pub cbSize: u32,
        pub rcMonitor: RECT,
        pub rcWork: RECT,
        pub dwFlags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn MonitorFromPoint(pt: POINT, dwFlags: u32) -> *mut c_void;
        pub fn GetMonitorInfoW(hmonitor: *mut c_void, lpmi: *mut MONITORINFO) -> i32;
        pub fn SetWindowPos(hwnd: isize, hwndInsertAfter: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        pub fn ShowWindow(hwnd: isize, nCmdShow: i32) -> i32;
        pub fn IsWindowVisible(hwnd: isize) -> i32;
    }

    pub const HWND_TOPMOST: isize = -1;
    pub const HWND_NOTOPMOST: isize = -2;
    pub const SWP_NOSIZE: u32 = 0x0001;
    pub const SWP_NOMOVE: u32 = 0x0002;
    pub const SWP_NOACTIVATE: u32 = 0x0010;
    pub const SW_HIDE: i32 = 0;
    pub const SW_SHOWNOACTIVATE: i32 = 4;
    pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
}

#[cfg(windows)]
fn hwnd_of(window: &WebviewWindow) -> Option<isize> {
    window.hwnd().ok().map(|hwnd| hwnd.0 as isize)
}

#[cfg(windows)]
fn work_area_at(x: i32, y: i32) -> (i32, i32, i32, i32) {
    unsafe {
        let monitor = win32::MonitorFromPoint(
            win32::POINT { x, y },
            win32::MONITOR_DEFAULTTONEAREST,
        );
        let mut info = win32::MONITORINFO {
            cbSize: std::mem::size_of::<win32::MONITORINFO>() as u32,
            rcMonitor: Default::default(),
            rcWork: Default::default(),
            dwFlags: 0,
        };
        if !monitor.is_null() && win32::GetMonitorInfoW(monitor, &mut info) != 0 {
            return (info.rcWork.left, info.rcWork.top, info.rcWork.right, info.rcWork.bottom);
        }
        (0, 0, 1920, 1040)
    }
}

#[cfg(not(windows))]
fn work_area_at(_x: i32, _y: i32) -> (i32, i32, i32, i32) {
    (0, 0, 1920, 1080)
}

fn is_window_visible(window: &WebviewWindow) -> bool {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(window) {
        return unsafe { win32::IsWindowVisible(hwnd) != 0 };
    }
    window.is_visible().unwrap_or(false)
}

fn show_inactive(window: &WebviewWindow) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(window) {
        unsafe {
            win32::ShowWindow(hwnd, win32::SW_SHOWNOACTIVATE);
        }
        return;
    }
    let _ = window.show();
}

fn hide_window(window: &WebviewWindow) {
    // show_inactive 用的是原生 ShowWindow，tao 内部仍以为窗口不可见；
    // 此时再调 window.hide() 会因内部标志未变化而被跳过，所以隐藏也用原生 API。
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(window) {
        unsafe {
            win32::ShowWindow(hwnd, win32::SW_HIDE);
        }
        return;
    }
    let _ = window.hide();
}

fn clamp_into_work_area(window: &WebviewWindow) {
    let Ok(pos) = window.outer_position() else { return; };
    let Ok(size) = window.outer_size() else { return; };
    let (left, top, right, bottom) = work_area_at(pos.x, pos.y);
    let width = size.width as i32;
    let height = size.height as i32;
    let min_x = left - width + 60.min(width);
    let max_x = right - 60.min(width);
    let min_y = top;
    let max_y = bottom - 40.min(height);
    let nx = pos.x.clamp(min_x.min(max_x), max_x.max(min_x));
    let ny = pos.y.clamp(min_y.min(max_y), max_y.max(min_y));
    if nx != pos.x || ny != pos.y {
        let _ = window.set_position(PhysicalPosition::new(nx, ny));
    }
}

fn apply_widget_size(window: &WebviewWindow, logical_width: f64, logical_height: f64) {
    if !logical_width.is_finite() || !logical_height.is_finite() {
        return;
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let width = (logical_width.max(96.0) * scale).round() as u32;
    let height = (logical_height.max(40.0) * scale).round() as u32;
    let Ok(pos) = window.outer_position() else { return; };
    let Ok(size) = window.outer_size() else { return; };
    if size.width == width && size.height == height {
        return;
    }
    let (left, top, right, bottom) = work_area_at(
        pos.x + size.width as i32 / 2,
        pos.y + size.height as i32 / 2,
    );
    let mut nx = pos.x + size.width as i32 - width as i32;
    let mut ny = pos.y + size.height as i32 - height as i32;
    nx = nx.clamp(left, (right - width as i32).max(left));
    ny = ny.clamp(top, (bottom - height as i32).max(top));
    let _ = window.set_size(PhysicalSize::new(width, height));
    let _ = window.set_position(PhysicalPosition::new(nx, ny));
}

fn enforce_topmost(window: &WebviewWindow, enabled: bool) {
    if !enabled || !is_window_visible(window) {
        return;
    }
    // 用原生 SetWindowPos 设置置顶，避免 tao 的内部可见标志与原生 ShowWindow 不同步。
    #[cfg(windows)]
    if let Some(hwnd) = hwnd_of(window) {
        unsafe {
            win32::SetWindowPos(
                hwnd,
                win32::HWND_TOPMOST,
                0,
                0,
                0,
                0,
                win32::SWP_NOMOVE | win32::SWP_NOSIZE | win32::SWP_NOACTIVATE,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = window.set_always_on_top(true);
}

fn toggle_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return; };
    if is_window_visible(&window) {
        hide_window(&window);
    } else {
        show_inactive(&window);
        let always_on_top = app
            .try_state::<AppState>()
            .map(|state| state.always_on_top.load(Ordering::Relaxed))
            .unwrap_or(true);
        enforce_topmost(&window, always_on_top);
    }
}

fn reveal_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return; };
    clamp_into_work_area(&window);
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    let always_on_top = app
        .try_state::<AppState>()
        .map(|state| state.always_on_top.load(Ordering::Relaxed))
        .unwrap_or(true);
    enforce_topmost(&window, always_on_top);
    let _ = window.emit("reveal", ());
    log_line(app, "second-instance: revealed existing window");
}

fn set_always_on_top(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.always_on_top.store(enabled, Ordering::Relaxed);
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(windows)]
        if let Some(hwnd) = hwnd_of(&window) {
            unsafe {
                win32::SetWindowPos(
                    hwnd,
                    if enabled { win32::HWND_TOPMOST } else { win32::HWND_NOTOPMOST },
                    0,
                    0,
                    0,
                    0,
                    win32::SWP_NOMOVE | win32::SWP_NOSIZE | win32::SWP_NOACTIVATE,
                );
            }
        }
        #[cfg(not(windows))]
        window.set_always_on_top(enabled).map_err(|e| e.to_string())?;
    }
    if let Some(item) = state.always_on_top_item.lock().unwrap().as_ref() {
        let _ = item.set_checked(enabled);
    }
    save_window_state(app);
    Ok(())
}

#[cfg(windows)]
fn autostart_enabled() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_READ)
        .ok()
        .and_then(|key| key.get_value::<String, _>("Pomodoro").ok())
        .is_some()
}

#[cfg(not(windows))]
fn autostart_enabled() -> bool {
    false
}

#[cfg(windows)]
fn set_autostart(enabled: bool) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| e.to_string())?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let value = format!("\"{}\"", exe.display());
        key.set_value("Pomodoro", &value).map_err(|e| e.to_string())?;
    } else {
        let _ = key.delete_value("Pomodoro");
    }
    Ok(())
}

#[cfg(not(windows))]
fn set_autostart(_enabled: bool) -> Result<(), String> {
    Err("autostart is only implemented on Windows".to_string())
}

#[tauri::command]
fn report_size(app: AppHandle, width: f64, height: f64) {
    let Some(window) = app.get_webview_window("main") else { return; };
    let Some(state) = app.try_state::<AppState>() else { return; };
    let first = !state.renderer_ready.swap(true, Ordering::SeqCst);
    apply_widget_size(&window, width, height);
    if first {
        let dir = app_data_dir(&app);
        let _ = fs::create_dir_all(&dir);
        let payload = serde_json::json!({ "at": now_ms(), "width": width, "height": height });
        let _ = fs::write(dir.join(READY_FILE), payload.to_string());
        show_inactive(&window);
        enforce_topmost(&window, state.always_on_top.load(Ordering::Relaxed));
        save_window_state(&app);
        log_line(&app, "renderer ready");
    }
}

#[tauri::command]
fn set_tooltip(app: AppHandle, text: String) {
    let Some(state) = app.try_state::<AppState>() else { return; };
    let text: String = text.chars().take(120).collect();
    let text = if text.trim().is_empty() { APP_TITLE.to_string() } else { text };
    if let Some(tray) = state.tray.lock().unwrap().as_ref() {
        let _ = tray.set_tooltip(Some(&text));
    };
}

#[tauri::command]
fn notify(app: AppHandle, body: String) {
    let body: String = body.chars().take(200).collect();
    if body.trim().is_empty() {
        return;
    }
    let _ = app
        .notification()
        .builder()
        .title(APP_TITLE)
        .body(body)
        .show();
}

#[tauri::command]
fn start_drag(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.start_dragging();
    }
}

#[tauri::command]
fn toggle_main_command(app: AppHandle) {
    toggle_main(&app);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    log_line(&app, "quit requested");
    app.exit(0);
}

#[tauri::command]
fn get_always_on_top(app: AppHandle) -> bool {
    app.try_state::<AppState>()
        .map(|state| state.always_on_top.load(Ordering::Relaxed))
        .unwrap_or(true)
}

#[tauri::command]
fn set_always_on_top_command(app: AppHandle, enabled: bool) -> Result<(), String> {
    set_always_on_top(&app, enabled)
}

#[tauri::command]
fn get_autostart() -> bool {
    autostart_enabled()
}

#[tauri::command]
fn set_autostart_command(app: AppHandle, enabled: bool) -> Result<(), String> {
    set_autostart(enabled)?;
    if let Some(state) = app.try_state::<AppState>() {
        if let Some(item) = state.autostart_item.lock().unwrap().as_ref() {
            let _ = item.set_checked(enabled);
        }
    }
    Ok(())
}

fn dir_is_writable(dir: &PathBuf) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".write-probe");
    match fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 选择应用数据根目录（同时作为 WebView2 的用户数据目录）：
/// 1. 环境变量 POMODORO_DATA_DIR（便携/隔离测试用）；
/// 2. %LOCALAPPDATA%\Pomodoro；
/// 3. 可执行文件旁的 app-data（便携版）；
/// 4. 系统临时目录\Pomodoro。
/// 这样可以避开受限环境下 AppData 拒绝写入导致的 WebView2 启动失败。
fn resolve_data_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("POMODORO_DATA_DIR") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        if !local.is_empty() {
            candidates.push(PathBuf::from(local).join("Pomodoro"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("app-data"));
        }
    }
    candidates.push(std::env::temp_dir().join("Pomodoro"));
    candidates.into_iter().find(|dir| dir_is_writable(dir))
}

fn main() {
    // 统一应用数据根目录，并让 Tauri 的 WebView2 默认数据目录跟随它。
    let mut context = tauri::generate_context!();
    if let Some(root) = resolve_data_root() {
        context.config_mut().app.app_directories_override =
            Some(tauri::utils::config::AppDirectoriesOverride::Root(root));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            reveal_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            report_size,
            set_tooltip,
            notify,
            start_drag,
            toggle_main_command,
            quit_app,
            get_always_on_top,
            set_always_on_top_command,
            get_autostart,
            set_autostart_command,
        ])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .ok_or("main window was not created")?;
            let handle = app.handle().clone();
            let saved = read_window_state(&handle);
            let always_on_top = saved.always_on_top;
            app.manage(AppState {
                always_on_top: AtomicBool::new(always_on_top),
                renderer_ready: AtomicBool::new(false),
                tray: Mutex::new(None),
                always_on_top_item: Mutex::new(None),
                autostart_item: Mutex::new(None),
                save_tx: Mutex::new(None),
            });

            let scale = window.scale_factor().unwrap_or(1.0);
            let (width, height) = match (saved.width, saved.height) {
                (Some(w), Some(h)) if w >= 96 && h >= 40 => (w, h),
                _ => (
                    (300.0 * scale).round() as u32,
                    (340.0 * scale).round() as u32,
                ),
            };
            let (center_x, center_y) = window
                .primary_monitor()
                .ok()
                .flatten()
                .map(|monitor| {
                    let pos = monitor.position();
                    let size = monitor.size();
                    (pos.x + size.width as i32 / 2, pos.y + size.height as i32 / 2)
                })
                .unwrap_or((0, 0));
            let (left, top, right, bottom) = work_area_at(center_x, center_y);
            let margin = (16.0 * scale).round() as i32;
            let (x, y) = match (saved.x, saved.y) {
                (Some(x), Some(y)) => (x, y),
                _ => (
                    right - width as i32 - margin,
                    bottom - height as i32 - margin,
                ),
            };
            let _ = window.set_size(PhysicalSize::new(width, height));
            let _ = window.set_position(PhysicalPosition::new(x, y));
            clamp_into_work_area(&window);
            let _ = (left, top);

            let show_hide_item = MenuItem::with_id(app, "toggle", "显示 / 隐藏浮窗", true, None::<&str>)?;
            let separator_a = PredefinedMenuItem::separator(app)?;
            let always_on_top_item = CheckMenuItem::with_id(
                app,
                "always_on_top",
                "始终置顶",
                true,
                always_on_top,
                None::<&str>,
            )?;
            let autostart_item = CheckMenuItem::with_id(
                app,
                "autostart",
                "开机自启",
                true,
                autostart_enabled(),
                None::<&str>,
            )?;
            let separator_b = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &show_hide_item,
                    &separator_a,
                    &always_on_top_item,
                    &autostart_item,
                    &separator_b,
                    &quit_item,
                ],
            )?;

            let tray = TrayIconBuilder::new()
                .icon(tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?)
                .tooltip(APP_TITLE)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "toggle" => toggle_main(app),
                    "always_on_top" => {
                        let state = app.state::<AppState>();
                        let new_value = !state.always_on_top.load(Ordering::Relaxed);
                        if let Err(error) = set_always_on_top(app, new_value) {
                            log_line(app, &format!("set always_on_top failed: {error}"));
                        }
                    }
                    "autostart" => {
                        let state = app.state::<AppState>();
                        let new_value = !autostart_enabled();
                        match set_autostart(new_value) {
                            Ok(()) => {
                                if let Some(item) = state.autostart_item.lock().unwrap().as_ref() {
                                    let _ = item.set_checked(new_value);
                                }
                            }
                            Err(error) => log_line(app, &format!("set autostart failed: {error}")),
                        }
                    }
                    "quit" => {
                        log_line(app, "quit from tray");
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_main(tray.app_handle());
                    }
                })
                .build(app)?;

            let state = app.state::<AppState>();
            *state.tray.lock().unwrap() = Some(tray);
            *state.always_on_top_item.lock().unwrap() = Some(always_on_top_item);
            *state.autostart_item.lock().unwrap() = Some(autostart_item);

            let (save_tx, save_rx) = mpsc::channel::<()>();
            *state.save_tx.lock().unwrap() = Some(save_tx);
            let worker_handle = handle.clone();
            std::thread::spawn(move || loop {
                match save_rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(()) => loop {
                        match save_rx.recv_timeout(Duration::from_millis(400)) {
                            Ok(()) => continue,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                if let Some(window) = worker_handle.get_webview_window("main") {
                                    clamp_into_work_area(&window);
                                }
                                save_window_state(&worker_handle);
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    },
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            });

            let topmost_handle = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(TOPMOST_INTERVAL_MS));
                if let Some(state) = topmost_handle.try_state::<AppState>() {
                    if state.always_on_top.load(Ordering::Relaxed) {
                        if let Some(window) = topmost_handle.get_webview_window("main") {
                            enforce_topmost(&window, true);
                        }
                    }
                }
            });

            let event_handle = handle.clone();
            let event_window = window.clone();
            window.on_window_event(move |event| match event {
                tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
                    if let Some(state) = event_handle.try_state::<AppState>() {
                        if let Some(tx) = state.save_tx.lock().unwrap().as_ref() {
                            let _ = tx.send(());
                        }
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    hide_window(&event_window);
                    save_window_state(&event_handle);
                    log_line(&event_handle, "close requested: hidden to tray");
                }
                _ => {}
            });

            log_line(&handle, "app started");
            Ok(())
        })
        .run(context)
        .expect("error while running Pomodoro");
}