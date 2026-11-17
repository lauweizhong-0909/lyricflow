// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[tokio::main]
async fn main() {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Foundation::{GetLastError, SetLastError, WIN32_ERROR, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};
        use windows::core::w;

        // If another instance of the overlay is already running, activate it and exit immediately.
        SetLastError(WIN32_ERROR(0));
        let handle = CreateMutexW(None, true, w!("Local\\YouTubeMusicLyricsOverlaySingleInstance_v2"));
        if handle.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            let mut hwnd = FindWindowW(None, w!("Lyrics Overlay")).ok();
            if hwnd.is_none() || hwnd.map(|h| h.0 as usize).unwrap_or(0) == 0 {
                hwnd = FindWindowW(None, w!("YouTube Music Lyrics Overlay")).ok();
            }
            if let Some(h) = hwnd {
                if h.0 as usize != 0 {
                    let _ = ShowWindow(h, SW_RESTORE);
                    let _ = ShowWindow(h, SW_SHOW);
                    let _ = SetForegroundWindow(h);
                }
            }
            return;
        }
    }

    let browser_flags = [
        "--remote-debugging-port=9222",
        "--enable-gpu-rasterization",
        "--enable-zero-copy",
        "--ignore-gpu-blocklist",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-sync",
        "--disable-extensions",
        "--disable-speech-api",
        "--disable-breakpad",
        "--disable-hang-monitor",
    ].join(" ");

    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", browser_flags);

    youtube_music_lyrics_overlay::run();
}
