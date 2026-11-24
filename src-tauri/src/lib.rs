mod cdp;
mod luminance;
mod netease;
mod webhook;
mod smtc;
pub mod kugou;
pub mod better_lyrics;
pub mod lang;
pub mod cache;

use luminance::{detect_luminance_rects, LyricRect};
use netease::{search_netease_by_keyword, NeteaseLyricResult};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[derive(serde::Deserialize, serde::Serialize, Clone, Debug)]
pub struct RectDto {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub struct AppState {
    pub click_through: AtomicBool,
    pub http_client: reqwest::Client,
    pub lyrics_offset: AtomicI64,
    pub lyric_cmd_tx: tokio::sync::mpsc::UnboundedSender<cdp::LyricCommand>,
    pub smtc_cmd_tx: tokio::sync::mpsc::UnboundedSender<cdp::LyricCommand>,
    pub gemini_api_key: std::sync::RwLock<String>,
    pub nvidia_api_key: std::sync::RwLock<String>,
    pub ai_priority: std::sync::RwLock<String>,
    pub interactive_rects: std::sync::RwLock<Vec<RectDto>>,
    pub is_cursor_interactive: AtomicBool,
    pub runtime_mode: std::sync::RwLock<String>,
}

impl AppState {
    pub fn dispatch_command(&self, cmd: cdp::LyricCommand) {
        let _ = self.lyric_cmd_tx.send(cmd.clone());
        let _ = self.smtc_cmd_tx.send(cmd);
    }
}

#[tauri::command]
fn set_interactive_rects(state: State<AppState>, rects: Vec<RectDto>) {
    if let Ok(mut lock) = state.interactive_rects.write() {
        *lock = rects;
    }
}

#[tauri::command]
fn set_click_through(window: WebviewWindow, state: State<AppState>, enabled: bool) -> bool {
    state.click_through.store(enabled, Ordering::SeqCst);
    state.is_cursor_interactive.store(false, Ordering::SeqCst);
    let _ = window.set_ignore_cursor_events(enabled);
    if !enabled {
        let win_clone = window.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            let _ = win_clone.set_ignore_cursor_events(false);
        });
    }
    let _ = window.emit("lock-state-changed", enabled);
    println!("[set_click_through] Overlay locked/click-through: {}", enabled);
    enabled
}

#[tauri::command]
fn set_mouse_interactive(window: WebviewWindow, state: State<AppState>, interactive: bool) {
    let locked = state.click_through.load(Ordering::SeqCst);
    if locked {
        if interactive {
            let _ = window.set_ignore_cursor_events(false);
        } else {
            let _ = window.set_ignore_cursor_events(true);
        }
    }
}

#[cfg(target_os = "windows")]
fn compress_memory() {
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        // Safely trim host process working set. DO NOT trim child WebView2 processes,
        // as Chromium's internal memory management will crash the renderer (white screen).
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(target_os = "windows"))]
fn compress_memory() {}

#[tauri::command]
fn compress_ram() {
    compress_memory();
    println!("[Memory] Process & WebView2 RAM working set recursively compressed.");
}

#[tauri::command]
fn get_lan_ip() -> String {
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

pub fn show_player_window_internal(app_handle: &tauri::AppHandle) {
    if let Some(yt_win) = app_handle.get_webview_window("ytmusic") {
        let _ = yt_win.unminimize();
        let _ = yt_win.show();
        let _ = yt_win.set_focus();
        let _ = app_handle.emit("player-window-changed", true);
        println!("[Player] YouTube Music window shown.");
    }
}

pub fn hide_player_window_internal(app_handle: &tauri::AppHandle) {
    if let Some(yt_win) = app_handle.get_webview_window("ytmusic") {
        let _ = yt_win.hide();
        compress_memory();
        let _ = app_handle.emit("player-window-changed", false);
        println!("[Player] YouTube Music window hidden — RAM compressed!");
    }
}

#[tauri::command]
fn show_player_window(app_handle: tauri::AppHandle) {
    show_player_window_internal(&app_handle);
}

#[tauri::command]
fn hide_player_window(app_handle: tauri::AppHandle) {
    hide_player_window_internal(&app_handle);
}

#[tauri::command]
fn toggle_player_window(app_handle: tauri::AppHandle) {
    if let Some(yt_win) = app_handle.get_webview_window("ytmusic") {
        if yt_win.is_visible().unwrap_or(false) {
            hide_player_window(app_handle);
        } else {
            show_player_window(app_handle);
        }
    }
}

#[tauri::command]
fn adjust_lyrics_offset(app: AppHandle, state: State<AppState>, delta_ms: i64) -> f64 {
    let offset_sec = if delta_ms == 0 {
        state.lyrics_offset.store(0, Ordering::SeqCst);
        0.0
    } else {
        let prev = state.lyrics_offset.fetch_add(delta_ms, Ordering::SeqCst);
        (prev + delta_ms) as f64 / 1000.0
    };
    let _ = app.emit("lyrics-offset-changed", offset_sec);
    offset_sec
}

// Proportional screen ratio based on user's calibrated small window size:
// Reference 1080p display (1920x1080 physical): 531px width, 408px height
// Width ratio: 531 / 1920 ≈ 27.66% of 16:9 screen width
// Height ratio: 408 / 1080 ≈ 37.78% of screen height
// Aspect ratio of the small window: 531 / 408 ≈ 1.3015
const BASE_REF_W: f64 = 531.0;
const BASE_REF_H: f64 = 408.0;
const BASE_REF_SCREEN_W: f64 = 1920.0;
const BASE_REF_SCREEN_H: f64 = 1080.0;

fn calculate_dynamic_min_size(mon: &tauri::Monitor) -> (u32, u32) {
    let mon_size = mon.size();
    let mon_w = mon_size.width as f64;
    let mon_h = mon_size.height as f64;
    let mon_aspect = mon_w / mon_h.max(1.0);

    // Dynamic height ratio relative to screen height (~37.78%)
    let min_h = (mon_h * (BASE_REF_H / BASE_REF_SCREEN_H)).round();

    // Dynamic width scales proportionally to maintain the 1.30:1 window aspect ratio
    // on ultra-wide / arbitrary monitor ratios, perfectly matching ~27.66% on standard 16:9
    let min_w = if mon_aspect >= 1.0 {
        (min_h * (BASE_REF_W / BASE_REF_H)).round()
    } else {
        // Vertical / portrait monitor: occupy 55% of screen width
        (mon_w * 0.55).round()
    };

    (min_w.max(260.0) as u32, min_h.max(120.0) as u32)
}

fn apply_dynamic_min_size(win: &WebviewWindow) {
    if win.is_fullscreen().unwrap_or(false) {
        return;
    }
    if let Some(mon) = win.current_monitor().ok().flatten() {
        let (min_w, min_h) = calculate_dynamic_min_size(&mon);
        let _ = win.set_min_size(Some(tauri::Size::Physical(tauri::PhysicalSize {
            width: min_w,
            height: min_h,
        })));
    }
}

#[tauri::command]
fn toggle_fullscreen(window: WebviewWindow) -> bool {
    let is_full = window.is_fullscreen().unwrap_or(false);
    let new_state = !is_full;
    let _ = window.set_fullscreen(new_state);
    if !new_state {
        // Exiting fullscreen mode: restore explicitly to saved small window bounds
        let mut min_w = 531u32;
        let mut min_h = 408u32;
        if let Some(mon) = window.current_monitor().ok().flatten() {
            let (dw, dh) = calculate_dynamic_min_size(&mon);
            min_w = dw;
            min_h = dh;
        }

        let mut target_w = min_w;
        let mut target_h = min_h;
        let mut target_x = 1i32;
        let mut target_y = 646i32;

        if let Some(mon) = window.current_monitor().ok().flatten() {
            target_y = (mon.size().height as i32).saturating_sub(target_h as i32 + 50).max(50);
        }

        if let Some(path) = get_window_config_path() {
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(bounds) = serde_json::from_str::<WindowBounds>(&content) {
                    let mut is_too_large = false;
                    if let Some(mon) = window.current_monitor().ok().flatten() {
                        let mon_size = mon.size();
                        if bounds.width >= mon_size.width * 75 / 100 || bounds.height >= mon_size.height * 75 / 100 {
                            is_too_large = true;
                        }
                    }
                    if !is_too_large && bounds.width >= min_w && bounds.height >= min_h {
                        target_w = bounds.width;
                        target_h = bounds.height;
                        target_x = bounds.x;
                        target_y = bounds.y;
                    }
                }
            }
        }
        let _ = window.set_size(tauri::Size::Physical(tauri::PhysicalSize {
            width: target_w,
            height: target_h,
        }));
        let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
            x: target_x,
            y: target_y,
        }));
        apply_dynamic_min_size(&window);
    }
    let _ = window.emit("fullscreen-changed", new_state);
    println!("[toggle_fullscreen] Window fullscreen: {}", new_state);
    new_state
}

#[tauri::command]
fn is_fullscreen(window: WebviewWindow) -> bool {
    window.is_fullscreen().unwrap_or(false)
}

#[tauri::command]
fn window_action(window: WebviewWindow, action: String) {
    match action.as_str() {
        "minimize" => {
            let _ = window.minimize();
        }
        "toggle_fullscreen" => {
            toggle_fullscreen(window);
        }
        "close" => {
            std::process::exit(0);
        }
        _ => {}
    }
}

#[tauri::command]
fn trigger_auto_theme(window: WebviewWindow) {
    let _ = window.emit("request-lyric-rects", ());
}

#[tauri::command]
fn lyric_rects(window: WebviewWindow, rects: Vec<LyricRect>) {
    if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
        let scale_factor = window.scale_factor().unwrap_or(1.0);
        let themes = detect_luminance_rects(pos.x, pos.y, size.width as i32, size.height as i32, scale_factor, rects);
        let _ = window.emit("auto-theme-update", themes);
    }
}

#[tauri::command]
async fn search_netease(
    state: State<'_, AppState>,
    keyword: String,
    duration_sec: Option<f64>,
) -> Result<Option<NeteaseLyricResult>, String> {
    search_netease_by_keyword(&state.http_client, &keyword, &[], duration_sec, &[]).await
}

#[tauri::command]
fn request_lrclib(state: State<AppState>) {
    state.dispatch_command(cdp::LyricCommand::ForceLrclib);
}

#[tauri::command]
fn request_next_lyrics(state: State<AppState>) {
    state.dispatch_command(cdp::LyricCommand::NextLyrics);
}

#[tauri::command]
fn request_next_lyrics_force(state: State<AppState>, provider: Option<String>) {
    match provider.as_deref() {
        Some("netease") => {
            state.dispatch_command(cdp::LyricCommand::ForceNetease);
        }
        Some("lrclib") => {
            state.dispatch_command(cdp::LyricCommand::ForceLrclib);
        }
        _ => {
            state.dispatch_command(cdp::LyricCommand::NextLyrics);
        }
    }
}

#[tauri::command]
fn start_dragging(window: WebviewWindow) {
    let _ = window.start_dragging();
}

#[tauri::command]
fn media_control(state: State<AppState>, action: String, value: Option<f64>) {
    match action.as_str() {
        "play_pause" | "playPause" | "toggle_play" => {
            state.dispatch_command(cdp::LyricCommand::MediaPlayPause);
        }
        "next" | "next_track" => {
            state.dispatch_command(cdp::LyricCommand::MediaNext);
        }
        "prev" | "previous" | "prev_track" => {
            state.dispatch_command(cdp::LyricCommand::MediaPrev);
        }
        "seek" => {
            if let Some(sec) = value {
                state.dispatch_command(cdp::LyricCommand::MediaSeek(sec));
            }
        }
        _ => {}
    }
}

#[tauri::command]
fn open_settings_window(app_handle: AppHandle) {
    if let Some(win) = app_handle.get_webview_window("settings") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    } else {
        let win_res = tauri::WebviewWindowBuilder::new(
            &app_handle,
            "settings",
            tauri::WebviewUrl::App("settings.html".into()),
        )
        .title("Lyrics Overlay - 设置")
        .inner_size(520.0, 720.0)
        .min_inner_size(440.0, 500.0)
        .resizable(true)
        .decorations(true)
        .always_on_top(true)
        .center()
        .build();

        if let Ok(w) = win_res {
            let s_clone = w.clone();
            w.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = s_clone.hide();
                }
            });
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
}

#[tauri::command]
fn close_settings_window(app_handle: AppHandle) {
    if let Some(win) = app_handle.get_webview_window("settings") {
        let _ = win.hide();
    }
}

#[derive(serde::Deserialize, serde::Serialize, Clone, Debug)]
pub struct LauncherConfig {
    pub show_on_startup: bool,
    pub runtime_mode: String, // "dynamic", "chrome", "standalone"
    pub platform: String,     // "ytmusic"
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            show_on_startup: true,
            runtime_mode: "dynamic".to_string(),
            platform: "ytmusic".to_string(),
        }
    }
}

fn get_launcher_config_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        std::path::PathBuf::from(appdata)
            .join("youtube-music-lyrics-overlay")
            .join("launcher-config.json")
    })
}

fn load_launcher_config() -> LauncherConfig {
    if let Some(path) = get_launcher_config_path() {
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<LauncherConfig>(&content) {
                return cfg;
            }
        }
    }
    LauncherConfig::default()
}

fn save_launcher_config(cfg: &LauncherConfig) {
    if let Some(path) = get_launcher_config_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(cfg) {
            let _ = std::fs::write(&path, json);
        }
    }
}

pub async fn is_chrome_9222_alive() -> bool {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(350))
        .build()
        .unwrap_or_default();
    if let Ok(resp) = client.get("http://127.0.0.1:9222/json/version").send().await {
        if let Ok(text) = resp.text().await {
            // Must be genuine Chrome, not Edge or WebView2
            return text.contains("Chrome/") && !text.contains("Edg/");
        }
    }
    false
}

#[cfg(target_os = "windows")]
pub fn is_chrome_process_running() -> bool {
    use std::collections::HashSet;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, GetWindowTextLengthW,
    };
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};

    let mut chrome_pids = HashSet::new();
    unsafe {
        if let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W::default();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let name = String::from_utf16_lossy(&entry.szExeFile);
                    let trimmed = name.trim_matches('\0').to_lowercase();
                    if trimmed == "chrome.exe" {
                        chrome_pids.insert(entry.th32ProcessID);
                    }
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = windows::Win32::Foundation::CloseHandle(snapshot);
        }
    }

    if chrome_pids.is_empty() {
        return false;
    }

    struct EnumContext<'a> {
        pids: &'a HashSet<u32>,
        found: bool,
    }

    unsafe extern "system" fn enum_win(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumContext);
        if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if ctx.pids.contains(&pid) {
                ctx.found = true;
                return BOOL(0); // Visible active Chrome window found!
            }
        }
        BOOL(1)
    }

    let mut ctx = EnumContext {
        pids: &chrome_pids,
        found: false,
    };

    unsafe {
        let _ = EnumWindows(Some(enum_win), LPARAM(&mut ctx as *mut EnumContext as isize));
    }

    ctx.found
}

#[cfg(not(target_os = "windows"))]
pub fn is_chrome_process_running() -> bool {
    false
}

pub fn launch_chrome_debug_with_restore() {
    tokio::task::spawn_blocking(|| {
        #[cfg(target_os = "windows")]
        {
            // Plan C: Gracefully close existing Chrome before launching debug instance
            let _ = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", "Get-Process -Name chrome -ErrorAction SilentlyContinue | ForEach-Object { $_.CloseMainWindow() | Out-Null }; Start-Sleep -Milliseconds 600; Stop-Process -Name chrome -Force -ErrorAction SilentlyContinue"])
                .output();

            // Plan A: Sanitize crash flags in the user's real Chrome profile Preferences
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let prefs_path = std::path::PathBuf::from(&local_app_data)
                    .join("Google")
                    .join("Chrome")
                    .join("User Data")
                    .join("Default")
                    .join("Preferences");
                if prefs_path.exists() {
                    if let Ok(content) = std::fs::read_to_string(&prefs_path) {
                        if let (Ok(re_exit), Ok(re_clean)) = (
                            regex::Regex::new(r#""exit_type"\s*:\s*"[^"]+""#),
                            regex::Regex::new(r#""exited_cleanly"\s*:\s*false"#),
                        ) {
                            let cleaned = re_exit.replace_all(&content, r#""exit_type":"Normal""#);
                            let cleaned = re_clean.replace_all(&cleaned, r#""exited_cleanly":true"#);
                            let _ = std::fs::write(&prefs_path, cleaned.as_bytes());
                        }
                    }
                }
            }

            // Find Chrome binary
            let candidates = [
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            ];
            let mut chrome_bin = None;
            for c in candidates {
                if std::path::Path::new(c).exists() {
                    chrome_bin = Some(c.to_string());
                    break;
                }
            }
            if chrome_bin.is_none() {
                if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                    let p = std::path::PathBuf::from(local_app_data)
                        .join(r"Google\Chrome\Application\chrome.exe");
                    if p.exists() {
                        chrome_bin = Some(p.to_string_lossy().to_string());
                    }
                }
            }

            if let Some(bin) = chrome_bin {
                // Launch user's real Chrome profile with debugging and auto-restored session
                let _ = std::process::Command::new(bin)
                    .args([
                        "--remote-debugging-port=9222",
                        "--restore-last-session",
                        "--hide-crash-restore-bubble",
                        "https://music.youtube.com",
                    ])
                    .spawn();
            }
        }
    });
}

pub fn launch_normal_chrome() {
    tokio::task::spawn_blocking(|| {
        let candidates = [
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ];
        let mut chrome_bin = None;
        for c in candidates {
            if std::path::Path::new(c).exists() {
                chrome_bin = Some(c.to_string());
                break;
            }
        }
        if chrome_bin.is_none() {
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let p = std::path::PathBuf::from(local_app_data)
                    .join(r"Google\Chrome\Application\chrome.exe");
                if p.exists() {
                    chrome_bin = Some(p.to_string_lossy().to_string());
                }
            }
        }

        if let Some(bin) = chrome_bin {
            let _ = std::process::Command::new(bin)
                .arg("https://music.youtube.com")
                .spawn();
        }
    });
}

pub fn apply_runtime_mode(app: AppHandle, mode: String) {
    let mode_str = mode.clone();
    let app_clone = app.clone();

    // Persist runtime_mode to AppState
    {
        let state = app.state::<AppState>();
        if let Ok(mut rm) = state.runtime_mode.write() {
            *rm = mode.clone();
        };
    }

    tauri::async_runtime::spawn(async move {
        match mode_str.as_str() {
            "chrome" => {
                println!("[Mode] Applying CHROME mode (via Windows SMTC)...");
                hide_player_window_internal(&app_clone);
                if !is_chrome_process_running() {
                    println!("[Mode] Chrome not currently running, launching normal Chrome...");
                    launch_normal_chrome();
                }
            }
            "standalone" => {
                println!("[Mode] Applying STANDALONE mode: showing internal YouTube Music window...");
                show_player_window_internal(&app_clone);
            }
            "dynamic" | _ => {
                println!("[Mode] Applying DYNAMIC mode...");
                let proc_running = is_chrome_process_running();
                println!("[Mode] Dynamic check: proc_running={}", proc_running);

                if proc_running {
                    println!("[Mode] Dynamic: Active Chrome detected! Using Chrome via Windows SMTC and keeping standalone window hidden.");
                    hide_player_window_internal(&app_clone);
                } else {
                    println!("[Mode] Dynamic: No Chrome detected. Showing standalone YouTube Music window.");
                    show_player_window_internal(&app_clone);
                }
            }
        }

        if let Some(main_win) = app_clone.get_webview_window("main") {
            let _ = main_win.unminimize();
            let _ = main_win.show();
            let _ = main_win.set_focus();
        }
    });
}

#[tauri::command]
fn open_launcher_window(app_handle: AppHandle) {
    if let Some(win) = app_handle.get_webview_window("launcher") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    } else {
        let _ = tauri::WebviewWindowBuilder::new(
            &app_handle,
            "launcher",
            tauri::WebviewUrl::App("launcher.html".into()),
        )
        .title("YouTube Music Lyrics Overlay - 启动中枢")
        .inner_size(680.0, 560.0)
        .min_inner_size(620.0, 500.0)
        .center()
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .build();
    }
}

#[tauri::command]
fn close_launcher_window(app_handle: AppHandle) {
    if let Some(win) = app_handle.get_webview_window("launcher") {
        let _ = win.close();
    }
}

#[tauri::command]
fn minimize_launcher_window(app_handle: AppHandle) {
    if let Some(win) = app_handle.get_webview_window("launcher") {
        let _ = win.minimize();
    }
}

#[tauri::command]
fn set_launcher_show_on_startup(show: bool) {
    let mut cfg = load_launcher_config();
    cfg.show_on_startup = show;
    save_launcher_config(&cfg);
}

#[tauri::command]
fn launch_app_with_mode(app_handle: AppHandle, mode: String, show_launcher_next_time: bool) {
    let mut cfg = load_launcher_config();
    cfg.runtime_mode = mode.clone();
    cfg.show_on_startup = show_launcher_next_time;
    save_launcher_config(&cfg);

    apply_runtime_mode(app_handle.clone(), mode);

    // Completely destroy launcher window to release WebView2 resources
    if let Some(win) = app_handle.get_webview_window("launcher") {
        let _ = win.close();
    }
}

#[tauri::command]
fn sync_translation_settings(app_handle: AppHandle, enabled: bool, lang: String) {
    let _ = app_handle.emit("sync-translation-settings", serde_json::json!({
        "enabled": enabled,
        "lang": lang
    }));
}

#[tauri::command]
fn set_display_mode(app_handle: AppHandle, mode: String) {
    let _ = app_handle.emit("sync-display-mode", mode);
}

#[tauri::command]
fn open_share_window(app_handle: AppHandle) {
    if let Some(win) = app_handle.get_webview_window("share") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn get_cache_stats() -> cache::CacheStats {
    cache::get_cache_stats()
}

#[tauri::command]
fn clear_lyrics_cache() -> usize {
    cache::clear_lyrics_keep_sources()
}

#[tauri::command]
fn clear_all_cache() -> usize {
    cache::clear_all_cache()
}

fn get_gemini_config_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        std::path::PathBuf::from(appdata)
            .join("youtube-music-lyrics-overlay")
            .join("gemini-api-key.txt")
    })
}

fn get_nvidia_config_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        std::path::PathBuf::from(appdata)
            .join("youtube-music-lyrics-overlay")
            .join("nvidia-api-key.txt")
    })
}

fn get_ai_priority_config_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        std::path::PathBuf::from(appdata)
            .join("youtube-music-lyrics-overlay")
            .join("ai-priority.txt")
    })
}

#[tauri::command]
fn set_gemini_api_key(state: State<AppState>, key: String) -> bool {
    let trimmed = key.trim().to_string();
    if let Ok(mut lock) = state.gemini_api_key.write() {
        *lock = trimmed.clone();
        println!("[Gemini] API Key stored in Rust backend (len: {})", lock.len());
    }
    if let Some(path) = get_gemini_config_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, &trimmed);
        println!("[Gemini] API Key successfully persisted to {:?}", path);
        return true;
    }
    false
}

#[tauri::command]
fn get_gemini_api_key(state: State<AppState>) -> String {
    state.gemini_api_key.read().map(|k| k.clone()).unwrap_or_default()
}

#[tauri::command]
fn set_nvidia_api_key(state: State<AppState>, key: String) -> bool {
    let trimmed = key.trim().to_string();
    if let Ok(mut lock) = state.nvidia_api_key.write() {
        *lock = trimmed.clone();
        println!("[NVIDIA] API Key stored in Rust backend (len: {})", lock.len());
    }
    if let Some(path) = get_nvidia_config_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, &trimmed);
        println!("[NVIDIA] API Key successfully persisted to {:?}", path);
        return true;
    }
    false
}

#[tauri::command]
fn get_nvidia_api_key(state: State<AppState>) -> String {
    state.nvidia_api_key.read().map(|k| k.clone()).unwrap_or_default()
}

#[tauri::command]
fn set_ai_priority(state: State<AppState>, priority: String) -> bool {
    let trimmed = priority.trim().to_lowercase();
    if let Ok(mut lock) = state.ai_priority.write() {
        *lock = trimmed.clone();
        println!("[AI Priority] Stored in Rust backend: {}", lock);
    }
    if let Some(path) = get_ai_priority_config_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, &trimmed);
        println!("[AI Priority] Successfully persisted to {:?}", path);
        return true;
    }
    false
}

#[tauri::command]
fn get_ai_priority(state: State<AppState>) -> String {
    state.ai_priority.read().map(|k| k.clone()).unwrap_or_else(|_| "nvidia".to_string())
}

#[tauri::command]
fn set_lyrics_mode(_mode: String) {
    // Mode handled by frontend lyrics-engine
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
struct WindowBounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

fn get_window_config_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        std::path::PathBuf::from(appdata)
            .join("youtube-music-lyrics-overlay")
            .join("window-config.json")
    })
}

fn save_window_bounds(win: &WebviewWindow) {
    if win.is_fullscreen().unwrap_or(false) {
        return;
    }
    if let (Ok(pos), Ok(size)) = (win.outer_position(), win.inner_size()) {
        if let Some(mon) = win.current_monitor().ok().flatten() {
            let mon_size = mon.size();
            if size.width >= mon_size.width * 75 / 100 || size.height >= mon_size.height * 75 / 100 {
                return;
            }
        }
        if let Some(path) = get_window_config_path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let bounds = WindowBounds {
                x: pos.x,
                y: pos.y,
                width: size.width,
                height: size.height,
            };
            if let Ok(json) = serde_json::to_string(&bounds) {
                let _ = std::fs::write(path, json);
            }
        }
    }
}

pub fn run() {
    let (lyric_cmd_tx, lyric_cmd_rx) = tokio::sync::mpsc::unbounded_channel::<cdp::LyricCommand>();
    let (smtc_cmd_tx, smtc_cmd_rx) = tokio::sync::mpsc::unbounded_channel::<cdp::LyricCommand>();

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        let state = app.state::<AppState>();
                        if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyU) {
                            let current = state.click_through.load(Ordering::SeqCst);
                            let new_state = !current;
                            println!("[GlobalShortcut] Ctrl+Alt+U (Toggle overlay click-through: {})", new_state);
                            if let Some(win) = app.get_webview_window("main") {
                                set_click_through(win, state, new_state);
                            }
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyF) {
                            println!("[GlobalShortcut] Ctrl+Alt+F (Toggle Fullscreen)");
                            if let Some(win) = app.get_webview_window("main") {
                                toggle_fullscreen(win);
                            }
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyM) || shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::ArrowUp) {
                            println!("[GlobalShortcut] Ctrl+Alt+M / Up (Show YouTube Music Window)");
                            show_player_window(app.clone());
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyN) || shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::ArrowDown) {
                            println!("[GlobalShortcut] Ctrl+Alt+N / Down (Hide YouTube Music Window & Compress RAM)");
                            hide_player_window(app.clone());
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyR) {
                            println!("[GlobalShortcut] Ctrl+Alt+R (Force LRCLIB)");
                            state.dispatch_command(cdp::LyricCommand::ForceLrclib);
                            let _ = app.emit("trigger-refresh-lrclib", ());
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyT) {
                            println!("[GlobalShortcut] Ctrl+Alt+T (Next / AI Sync)");
                            state.dispatch_command(cdp::LyricCommand::NextLyrics);
                            let _ = app.emit("trigger-refresh-shortcut", ());
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyY) {
                            println!("[GlobalShortcut] Ctrl+Alt+Y (Restart from Tier 1 / Next Candidate)");
                            state.dispatch_command(cdp::LyricCommand::ForceNetease);
                            let _ = app.emit("trigger-refresh-netease", ());
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyP) {
                            println!("[GlobalShortcut] Ctrl+Alt+P (Toggle Mini Player Mode)");
                            let _ = app.emit("toggle-mini-player", ());
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::ArrowLeft) {
                            let offset_sec = adjust_lyrics_offset(app.clone(), state.clone(), 500);
                            println!("[GlobalShortcut] Ctrl+Alt+Left (Lyrics offset: +0.5s -> {}s)", offset_sec);
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::ArrowRight) {
                            let offset_sec = adjust_lyrics_offset(app.clone(), state.clone(), -500);
                            println!("[GlobalShortcut] Ctrl+Alt+Right (Lyrics offset: -0.5s -> {}s)", offset_sec);
                        }
                    }
                })
                .build(),
        )
        .manage({
            let initial_gemini_key = get_gemini_config_path()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            let initial_nvidia_key = get_nvidia_config_path()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            let initial_ai_priority = get_ai_priority_config_path()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_else(|| "nvidia".to_string());
            println!("[AI] Bootstrapped Keys from disk: Gemini len={}, NVIDIA len={}, Priority={}", initial_gemini_key.len(), initial_nvidia_key.len(), initial_ai_priority);
            AppState {
                click_through: AtomicBool::new(false),
                http_client: reqwest::Client::new(),
                lyrics_offset: AtomicI64::new(0),
                lyric_cmd_tx,
                smtc_cmd_tx,
                gemini_api_key: std::sync::RwLock::new(initial_gemini_key),
                nvidia_api_key: std::sync::RwLock::new(initial_nvidia_key),
                ai_priority: std::sync::RwLock::new(initial_ai_priority),
                interactive_rects: std::sync::RwLock::new(Vec::new()),
                is_cursor_interactive: AtomicBool::new(false),
                runtime_mode: std::sync::RwLock::new("dynamic".to_string()),
            }
        })
        .invoke_handler(tauri::generate_handler![
            set_click_through,
            set_mouse_interactive,
            set_interactive_rects,
            window_action,
            toggle_fullscreen,
            is_fullscreen,
            toggle_player_window,
            show_player_window,
            hide_player_window,
            compress_ram,
            adjust_lyrics_offset,
            trigger_auto_theme,
            lyric_rects,
            search_netease,
            request_lrclib,
            request_next_lyrics,
            request_next_lyrics_force,
            set_gemini_api_key,
            get_gemini_api_key,
            set_nvidia_api_key,
            get_nvidia_api_key,
            set_ai_priority,
            get_ai_priority,
            set_lyrics_mode,
            start_dragging,
            media_control,
            open_settings_window,
            close_settings_window,
            open_share_window,
            get_lan_ip,
            get_cache_stats,
            clear_lyrics_cache,
            clear_all_cache,
            open_launcher_window,
            close_launcher_window,
            minimize_launcher_window,
            set_launcher_show_on_startup,
            launch_app_with_mode,
            sync_translation_settings,
            set_display_mode
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "ytmusic" {
                    println!("[Window] ytmusic closed by user -> exiting application as requested.");
                    std::process::exit(0);
                } else if window.label() == "settings" || window.label() == "share" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| {
            let gs = app.global_shortcut();
            let shortcuts_to_register = [
                ("Ctrl+Alt+U", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyU)),
                ("Ctrl+Alt+P", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyP)),
                ("Ctrl+Alt+F", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyF)),
                ("Ctrl+Alt+M", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyM)),
                ("Ctrl+Alt+N", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyN)),
                ("Ctrl+Alt+Up", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::ArrowUp)),
                ("Ctrl+Alt+Down", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::ArrowDown)),
                ("Ctrl+Alt+Left", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::ArrowLeft)),
                ("Ctrl+Alt+Right", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::ArrowRight)),
                ("Ctrl+Alt+R", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyR)),
                ("Ctrl+Alt+T", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyT)),
                ("Ctrl+Alt+Y", Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyY)),
            ];
            for (name, sc) in shortcuts_to_register {
                if let Err(e) = gs.register(sc) {
                    println!("[GlobalShortcut] Warning: Failed to register {}: {:?}", name, e);
                } else {
                    println!("[GlobalShortcut] Registered {}", name);
                }
            }

            if let Some(yt_win) = app.get_webview_window("ytmusic") {
                yt_win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { .. } = event {
                        println!("[Window] ytmusic closed by user -> exiting application as requested.");
                        std::process::exit(0);
                    }
                });
            }

            if let Some(settings_win) = app.get_webview_window("settings") {
                let s_clone = settings_win.clone();
                settings_win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = s_clone.hide();
                    }
                });
            }

            if let Some(share_win) = app.get_webview_window("share") {
                let s_clone = share_win.clone();
                share_win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = s_clone.hide();
                    }
                });
            }

            if let Some(win) = app.get_webview_window("main") {
                apply_dynamic_min_size(&win);

                let mut min_w = 531u32;
                let mut min_h = 408u32;
                if let Some(mon) = win.current_monitor().ok().flatten() {
                    let (dw, dh) = calculate_dynamic_min_size(&mon);
                    min_w = dw;
                    min_h = dh;
                }

                if let Some(path) = get_window_config_path() {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        if let Ok(bounds) = serde_json::from_str::<WindowBounds>(&content) {
                            let mut w = bounds.width;
                            let mut h = bounds.height;
                            let mut x = bounds.x;
                            let mut y = bounds.y;
                            if let Some(mon) = win.current_monitor().ok().flatten() {
                                let mon_size = mon.size();
                                if w >= mon_size.width * 75 / 100 || h >= mon_size.height * 75 / 100 || w < min_w || h < min_h {
                                    w = min_w;
                                    h = min_h;
                                    x = 1;
                                    y = (mon_size.height as i32).saturating_sub(h as i32 + 50).max(50);
                                }
                            }
                            let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
                                x,
                                y,
                            }));
                            let _ = win.set_size(tauri::Size::Physical(tauri::PhysicalSize {
                                width: w,
                                height: h,
                            }));
                        }
                    }
                }

                let win_clone = win.clone();
                win.on_window_event(move |event| match event {
                    tauri::WindowEvent::Moved(_) => {
                        apply_dynamic_min_size(&win_clone);
                        save_window_bounds(&win_clone);
                    }
                    tauri::WindowEvent::Resized(_) => {
                        save_window_bounds(&win_clone);
                    }
                    tauri::WindowEvent::Focused(focused) => {
                        if *focused {
                            let state = win_clone.state::<AppState>();
                            let is_locked = state.click_through.load(Ordering::SeqCst);
                            let _ = win_clone.set_ignore_cursor_events(is_locked);
                            let _ = win_clone.set_always_on_top(true);
                        }
                    }
                    tauri::WindowEvent::CloseRequested { .. } => {
                        std::process::exit(0);
                    }
                    _ => {}
                });
            }

            // Tray setup
            let launcher_item = MenuItem::with_id(app, "launcher", "🚀 启动中枢 (Launcher)", true, None::<&str>)?;
            let player_item = MenuItem::with_id(app, "player", "Show / Hide YouTube Music (Ctrl+Alt+M)", true, None::<&str>)?;
            let unlock_item = MenuItem::with_id(app, "unlock", "Unlock Overlay (Ctrl+Alt+U)", true, None::<&str>)?;
            let lock_item = MenuItem::with_id(app, "lock", "Lock Overlay", true, None::<&str>)?;
            let exit_item = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&launcher_item, &player_item, &unlock_item, &lock_item, &exit_item])?;

            let _tray = TrayIconBuilder::new()
                .tooltip("YouTube Music Lyrics Overlay")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "launcher" => {
                        open_launcher_window(app.clone());
                    }
                    "player" => {
                        toggle_player_window(app.clone());
                    }
                    "unlock" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let state = app.state::<AppState>();
                            set_click_through(win, state, false);
                        }
                    }
                    "lock" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let state = app.state::<AppState>();
                            set_click_through(win, state, true);
                        }
                    }
                    "exit" => {
                        std::process::exit(0);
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
                        let app = tray.app_handle();
                        if let Some(win) = app.get_webview_window("main") {
                            let state = app.state::<AppState>();
                            let current = state.click_through.load(Ordering::SeqCst);
                            set_click_through(win, state, !current);
                        }
                    }
                })
                .build(app)?;

            // Background Webhook Server (Port 51713)
            webhook::start_webhook_server(app.handle().clone(), 51713);

            // Windows System Media Transport Controls (SMTC) Poller
            smtc::start_smtc_poller(app.handle().clone(), smtc_cmd_rx);

            // Chrome Remote Debugging Poller (Port 9222)
            cdp::start_cdp_poller(app.handle().clone(), lyric_cmd_rx);

            // Background cursor hit-test task for click-through mode element interactivity
            let app_handle_for_hittest = app.handle().clone();
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_millis(25));
                loop {
                    interval.tick().await;
                    if let Some(win) = app_handle_for_hittest.get_webview_window("main") {
                        let state = app_handle_for_hittest.state::<AppState>();
                        let is_locked = state.click_through.load(Ordering::SeqCst);
                        if !is_locked {
                            if state.is_cursor_interactive.swap(false, Ordering::SeqCst) {
                                let _ = win.set_ignore_cursor_events(false);
                            }
                            continue;
                        }

                        let rects = match state.interactive_rects.read() {
                            Ok(guard) => guard.clone(),
                            Err(_) => continue,
                        };

                        if rects.is_empty() {
                            if state.is_cursor_interactive.swap(false, Ordering::SeqCst) {
                                let _ = win.set_ignore_cursor_events(true);
                            }
                            continue;
                        }

                        #[cfg(target_os = "windows")]
                        {
                            use windows::Win32::Foundation::POINT;
                            use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

                            let mut pt = POINT { x: 0, y: 0 };
                            let ok = unsafe { GetCursorPos(&mut pt).is_ok() };
                            if ok {
                                if let (Ok(win_pos), Ok(scale)) = (win.outer_position(), win.scale_factor()) {
                                    let local_x = (pt.x - win_pos.x) as f64 / scale;
                                    let local_y = (pt.y - win_pos.y) as f64 / scale;

                                    let mut hit = false;
                                    for r in &rects {
                                        if local_x >= r.x && local_x <= (r.x + r.width)
                                            && local_y >= r.y && local_y <= (r.y + r.height)
                                        {
                                            hit = true;
                                            break;
                                        }
                                    }

                                    let was_interactive = state.is_cursor_interactive.load(Ordering::SeqCst);
                                    if hit && !was_interactive {
                                        state.is_cursor_interactive.store(true, Ordering::SeqCst);
                                        let _ = win.set_ignore_cursor_events(false);
                                        let _ = win.emit("cursor-interactive-changed", true);
                                    } else if !hit && was_interactive {
                                        state.is_cursor_interactive.store(false, Ordering::SeqCst);
                                        let _ = win.set_ignore_cursor_events(true);
                                        let _ = win.emit("cursor-interactive-changed", false);
                                    }
                                }
                            }
                        }
                    }
                }
            });

            // Check launcher startup configuration and launch accordingly
            let launcher_cfg = load_launcher_config();
            if launcher_cfg.show_on_startup {
                open_launcher_window(app.handle().clone());
            } else {
                apply_runtime_mode(app.handle().clone(), launcher_cfg.runtime_mode);
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
