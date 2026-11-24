use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

use crate::cdp::{self, LrcLine, LyricCommand, SEARCH_ID_COUNTER};

fn simple_track_hash(title: &str, artist: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    title.to_lowercase().hash(&mut hasher);
    artist.to_lowercase().hash(&mut hasher);
    format!("yt_{:016x}", hasher.finish())
}

pub fn start_smtc_poller(
    app_handle: AppHandle,
    mut lyric_cmd_rx: tokio::sync::mpsc::UnboundedReceiver<LyricCommand>,
) {
    tauri::async_runtime::spawn(async move {
        println!("[SMTC] Starting Windows System Media Transport Controls poller...");

        let mut current_title = String::new();
        let mut current_artist = String::new();
        let mut prev_title = String::new();
        let mut prev_artist = String::new();
        let mut prev_duration: f64 = 0.0;
        let current_video_id = Arc::new(Mutex::new(String::new()));
        let mut _current_song_start = std::time::Instant::now();
        let mut smoothed_playback_sec: f64 = 0.0;
        let mut last_raw_live_sec: f64 = -999.0;
        let mut last_tick_time = std::time::Instant::now();
        let mut current_duration_sec: f64 = 0.0;
        let mut is_playing = false;

        let lrc_lines = Arc::new(Mutex::new(Vec::<LrcLine>::new()));
        let is_fetching = Arc::new(AtomicBool::new(false));
        let skipped_netease = Arc::new(Mutex::new(Vec::<i64>::new()));
        let current_netease_id = Arc::new(Mutex::new(Option::<i64>::None));
        let skipped_lrclib = Arc::new(Mutex::new(Vec::<i64>::new()));
        let current_lrclib_id = Arc::new(Mutex::new(Option::<i64>::None));
        let skipped_kugou = Arc::new(Mutex::new(Vec::<String>::new()));
        let current_kugou_hash = Arc::new(Mutex::new(Option::<String>::None));
        let skip_isrc = Arc::new(AtomicBool::new(false));
        let skip_better_lyrics = Arc::new(AtomicBool::new(false));
        let current_active_source = Arc::new(Mutex::new(Option::<String>::None));

        let mut poll_interval = tokio::time::interval(Duration::from_millis(250));
        let mut last_status = String::new();
        let mut has_ever_seen_chrome = false;

        loop {
            tokio::select! {
                cmd = lyric_cmd_rx.recv() => {
                    if let Some(cmd) = cmd {
                        handle_media_command(&cmd).await;
                    }
                }
                _ = poll_interval.tick() => {
                    // Check active runtime mode
                    let current_mode = {
                        let state = app_handle.state::<crate::AppState>();
                        state.runtime_mode.read().map(|m| m.clone()).unwrap_or_else(|_| "dynamic".to_string())
                    };

                    if current_mode == "standalone" {
                        // In pure standalone mode, let CDP handle the internal window
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        continue;
                    }

                    // Query Windows SMTC session manager
                    let manager = match GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
                        Ok(op) => match op.get() {
                            Ok(mgr) => mgr,
                            Err(_) => continue,
                        },
                        Err(_) => continue,
                    };

                    let session = find_chrome_session(&manager);
                    if let Some(session) = session {
                        // Read playback status (playing if not explicitly paused/stopped/closed)
                        if let Ok(info) = session.GetPlaybackInfo() {
                            if let Ok(status) = info.PlaybackStatus() {
                                is_playing = status != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused
                                    && status != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped
                                    && status != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed;
                            }
                        }

                        // Monotonic continuous timeline tracking
                        let now = std::time::Instant::now();
                        let dt = now.duration_since(last_tick_time).as_secs_f64();
                        last_tick_time = now;

                        // Continuously progress forward at 1.0x speed
                        if is_playing {
                            smoothed_playback_sec += dt;
                        }

                        if let Ok(timeline) = session.GetTimelineProperties() {
                            if let Ok(pos) = timeline.Position() {
                                let live_sec = pos.Duration as f64 / 10_000_000.0;
                                // Only react if Chrome actually emitted a FRESH non-stale position update
                                if (live_sec - last_raw_live_sec).abs() > 0.05 {
                                    last_raw_live_sec = live_sec;
                                    let diff = live_sec - smoothed_playback_sec;
                                    if diff.abs() > 2.5 {
                                        // Manual seek or track skip: snap immediately
                                        // BUT never snap back to 0.0 if already progressing well past 3.0s!
                                        // A sudden 0.0s is Chrome's default empty SMTC position artifact.
                                        if live_sec > 0.5 || smoothed_playback_sec < 3.0 {
                                            println!("[SMTC Timeline] ⏩ Seek detected: {:.2}s -> {:.2}s", smoothed_playback_sec, live_sec);
                                            smoothed_playback_sec = live_sec;
                                        }
                                    } else if diff.abs() > 0.3 {
                                        // Small drift correction: nudge by 15% of diff
                                        smoothed_playback_sec += diff * 0.15;
                                    }
                                }
                            }
                            if let Ok(end) = timeline.EndTime() {
                                current_duration_sec = end.Duration as f64 / 10_000_000.0;
                            }
                        }

                        // Read media properties (Title, Artist)
                        if let Ok(prop_op) = session.TryGetMediaPropertiesAsync() {
                            if let Ok(props) = prop_op.get() {
                                let title = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default().trim().to_string();
                                let artist = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default().trim().to_string();

                                if !title.is_empty() {
                                    let is_title_same = !current_title.is_empty() && crate::lang::is_title_match(&title, &current_title);
                                    let is_artist_same = artist.is_empty()
                                        || current_artist.is_empty()
                                        || {
                                            let a_norm = crate::lang::normalize_for_match(&artist);
                                            let ca_norm = crate::lang::normalize_for_match(&current_artist);
                                            a_norm == ca_norm || a_norm.contains(&ca_norm) || ca_norm.contains(&a_norm)
                                        };
                                    let is_same_song = is_title_same && is_artist_same;

                                    if is_same_song {
                                        // If current_artist was empty or shorter, upgrade to fuller artist string
                                        if (current_artist.is_empty() && !artist.is_empty()) || (artist.len() > current_artist.len() && artist.contains(&current_artist)) {
                                            current_artist = artist.clone();
                                        }
                                    } else {
                                        println!("[SMTC] 🎵 New song detected from Chrome: '{}' - '{}'", title, artist);

                                        // 1. Auto-save previous track to shared cache if it had lyrics
                                        let prev_lines = lrc_lines.lock().await.clone();
                                        if !prev_title.is_empty() && !prev_lines.is_empty() {
                                            let resolved_vid = current_video_id.lock().await.clone();
                                            let vid = if !resolved_vid.is_empty() {
                                                resolved_vid
                                            } else {
                                                simple_track_hash(&prev_title, &prev_artist)
                                            };
                                            let state = app_handle.state::<crate::AppState>();
                                            let prev_offset = state.lyrics_offset.load(Ordering::SeqCst);
                                            let prev_source_name = current_active_source.lock().await.clone();
                                            let (provider, tier, resource_id) = match prev_source_name.as_deref() {
                                                Some("kugou_krc") => ("kugou_krc".to_string(), 1, current_kugou_hash.lock().await.clone()),
                                                Some("netease") => ("netease".to_string(), 2, current_netease_id.lock().await.map(|i| i.to_string())),
                                                Some("lrclib") => ("lrclib".to_string(), 3, None),
                                                _ => ("lrclib".to_string(), 2, None),
                                            };
                                            let entry = crate::cache::SongCacheEntry {
                                                video_id: vid,
                                                title: prev_title.clone(),
                                                artist: prev_artist.clone(),
                                                duration: if prev_duration > 0.0 { Some(prev_duration) } else { None },
                                                source: crate::cache::LyricSourceInfo { provider, tier, resource_id },
                                                user_offset: prev_offset,
                                                lyrics: Some(prev_lines),
                                                updated_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
                                            };
                                            let _ = crate::cache::save_cache(&entry);
                                        }

                                        prev_title = title.clone();
                                        prev_artist = artist.clone();
                                        prev_duration = current_duration_sec;

                                        current_title = title.clone();
                                        current_artist = artist.clone();
                                        _current_song_start = std::time::Instant::now();
                                        smoothed_playback_sec = 0.0;
                                        last_raw_live_sec = -999.0;
                                        last_tick_time = std::time::Instant::now();

                                        *lrc_lines.lock().await = Vec::new();
                                        *skipped_netease.lock().await = Vec::new();
                                        *current_netease_id.lock().await = None;
                                        *skipped_lrclib.lock().await = Vec::new();
                                        *current_lrclib_id.lock().await = None;
                                        *skipped_kugou.lock().await = Vec::new();
                                        *current_kugou_hash.lock().await = None;
                                        skip_isrc.store(false, Ordering::SeqCst);
                                        skip_better_lyrics.store(false, Ordering::SeqCst);
                                        *current_active_source.lock().await = None;
                                        *current_video_id.lock().await = String::new();

                                        // 2. Check if this song is ALREADY in the unified cache!
                                        let mut hit_cache = false;
                                        if let Some(cached) = crate::cache::load_cache_by_title_artist(&current_title, &current_artist) {
                                            if let Some(lines) = cached.lyrics {
                                                if !lines.is_empty() {
                                                    println!("[SMTC Cache] ⚡ Hit local shared cache for '{} - {}' (video_id: '{}', offset: {}ms, {} lines)",
                                                        current_title, current_artist, cached.video_id, cached.user_offset, lines.len());
                                                    *current_video_id.lock().await = cached.video_id.clone();
                                                    let state = app_handle.state::<crate::AppState>();
                                                    state.lyrics_offset.store(cached.user_offset, Ordering::SeqCst);

                                                    *current_active_source.lock().await = Some(cached.source.provider.clone());
                                                    if cached.source.provider == "kugou_krc" {
                                                        *current_kugou_hash.lock().await = cached.source.resource_id.clone();
                                                    } else if cached.source.provider == "netease" {
                                                        *current_netease_id.lock().await = cached.source.resource_id.as_deref().and_then(|r| r.parse::<i64>().ok());
                                                    }

                                                    *lrc_lines.lock().await = lines;
                                                    hit_cache = true;
                                                }
                                            }
                                        }

                                        if !hit_cache {
                                            // Reset offset to 0 on new uncached song
                                            let state = app_handle.state::<crate::AppState>();
                                            state.lyrics_offset.store(0, Ordering::SeqCst);

                                            // 3. Resolve real YouTube Music video_id in background
                                            let title_c = current_title.clone();
                                            let artist_c = current_artist.clone();
                                            let vid_holder = current_video_id.clone();
                                            tauri::async_runtime::spawn(async move {
                                                if let Some(vid) = crate::cache::resolve_youtube_video_id(&title_c, &artist_c).await {
                                                    *vid_holder.lock().await = vid;
                                                }
                                            });

                                            let search_id = SEARCH_ID_COUNTER.fetch_add(1, Ordering::SeqCst) + 1;
                                            let dur_mutex = Arc::new(Mutex::new(if current_duration_sec > 0.0 { Some(current_duration_sec) } else { None }));
                                            let isrc_mutex = Arc::new(Mutex::new(None));

                                            cdp::fetch_hybrid_lyrics(
                                                app_handle.clone(),
                                                search_id,
                                                isrc_mutex,
                                                current_title.clone(),
                                                current_artist.clone(),
                                                dur_mutex,
                                                lrc_lines.clone(),
                                                is_fetching.clone(),
                                                skipped_netease.clone(),
                                                current_netease_id.clone(),
                                                skipped_lrclib.clone(),
                                                current_lrclib_id.clone(),
                                                skipped_kugou.clone(),
                                                current_kugou_hash.clone(),
                                                skip_isrc.clone(),
                                                skip_better_lyrics.clone(),
                                                current_active_source.clone(),
                                                false,
                                            ).await;
                                        }
                                    }
                                }
                            }
                        }

                        // Add user offset to smoothed monotonic time
                        let state = app_handle.state::<crate::AppState>();
                        let offset_ms = state.lyrics_offset.load(Ordering::SeqCst);
                        let offset_sec = offset_ms as f64 / 1000.0;
                        let effective_sec = (smoothed_playback_sec + offset_sec).max(0.0);

                        has_ever_seen_chrome = true;
                        if current_mode == "dynamic" {
                            // Chrome is actively playing in dynamic mode -> hide standalone window
                            crate::hide_player_window_internal(&app_handle);
                        }
                        if last_status != "connected" {
                            last_status = "connected".to_string();
                            let _ = app_handle.emit("chrome-status", serde_json::json!({
                                "status": "connected",
                                "message": "Connected to Chrome"
                            }));
                        }

                        // Match current lyrics
                        let lines_guard = lrc_lines.lock().await;
                        if !lines_guard.is_empty() {
                            let (active_idx, _, _) = find_active_lyrics(&lines_guard, effective_sec);
                            let all_objs: Vec<serde_json::Value> = lines_guard.iter().map(|l| serde_json::json!({
                                "time": l.time,
                                "text": cdp::format_lyric_line(&l.text),
                                "translation": l.translation.as_deref().map(cdp::format_lyric_line),
                                "romaji": l.romaji.as_deref().map(cdp::format_lyric_line),
                                "words": l.words,
                            })).collect();

                            let curr_obj = if active_idx < lines_guard.len() {
                                let l = &lines_guard[active_idx];
                                serde_json::json!({
                                    "time": l.time,
                                    "text": cdp::format_lyric_line(&l.text),
                                    "translation": l.translation.as_deref().map(cdp::format_lyric_line),
                                    "romaji": l.romaji.as_deref().map(cdp::format_lyric_line),
                                    "words": l.words,
                                })
                            } else {
                                serde_json::Value::Null
                            };

                            let next_obj = if active_idx + 1 < lines_guard.len() {
                                let l = &lines_guard[active_idx + 1];
                                serde_json::json!({
                                    "time": l.time,
                                    "text": cdp::format_lyric_line(&l.text),
                                    "translation": l.translation.as_deref().map(cdp::format_lyric_line),
                                    "romaji": l.romaji.as_deref().map(cdp::format_lyric_line),
                                    "words": l.words,
                                })
                            } else {
                                serde_json::Value::Null
                            };

                            let _ = app_handle.emit("lyrics-update", serde_json::json!({
                                "source": "lrclib_synced",
                                "title": current_title,
                                "artist": current_artist,
                                "artwork": "",
                                "isPlaying": is_playing,
                                "current": curr_obj,
                                "next": next_obj,
                                "all": all_objs,
                                "index": active_idx,
                                "progress": format_time(effective_sec, current_duration_sec),
                                "total": lines_guard.len(),
                                "currentSec": effective_sec,
                                "durationSec": current_duration_sec
                            }));
                        } else if !current_title.is_empty() {
                            let _ = app_handle.emit("lyrics-update", serde_json::json!({
                                "source": "no_lyrics",
                                "title": current_title,
                                "artist": current_artist,
                                "artwork": "",
                                "isPlaying": is_playing,
                                "current": serde_json::Value::Null,
                                "next": serde_json::Value::Null,
                                "all": Vec::<serde_json::Value>::new(),
                                "index": 0,
                                "progress": format_time(effective_sec, current_duration_sec),
                                "total": 0,
                                "currentSec": effective_sec,
                                "durationSec": current_duration_sec
                            }));
                        }
                    } else {
                        let chrome_active = crate::is_chrome_process_running();
                        if chrome_active {
                            has_ever_seen_chrome = true;
                        }

                        if last_status != "waiting" {
                            last_status = "waiting".to_string();
                            let _ = app_handle.emit("chrome-status", serde_json::json!({
                                "status": "waiting",
                                "message": "Waiting for Chrome audio playback..."
                            }));
                        }

                        if !chrome_active {
                            if current_mode == "dynamic" {
                                // Dynamic mode: Chrome has no active visible window -> automatically pop up standalone window!
                                crate::show_player_window_internal(&app_handle);
                            } else if has_ever_seen_chrome && current_mode == "chrome" {
                                println!("[SMTC] Chrome is closed -> exiting application as requested.");
                                std::process::exit(0);
                            }
                        }
                    }
                }
            }
        }
    });
}

fn find_chrome_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    if let Ok(cur) = manager.GetCurrentSession() {
        if is_chrome_or_browser_session(&cur) {
            return Some(cur);
        }
    }
    if let Ok(sessions) = manager.GetSessions() {
        for s in sessions {
            if is_chrome_or_browser_session(&s) {
                return Some(s);
            }
        }
    }
    None
}

fn is_chrome_or_browser_session(session: &GlobalSystemMediaTransportControlsSession) -> bool {
    if let Ok(app_id) = session.SourceAppUserModelId() {
        let id_str = app_id.to_string_lossy().to_lowercase();
        return id_str.contains("chrome") || id_str.contains("brave") || id_str.contains("edge");
    }
    false
}

async fn handle_media_command(cmd: &LyricCommand) {
    if let Ok(manager) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
        if let Ok(mgr) = manager.get() {
            if let Some(session) = find_chrome_session(&mgr) {
                match cmd {
                    LyricCommand::MediaPlayPause => {
                        let _ = session.TryTogglePlayPauseAsync();
                    }
                    LyricCommand::MediaNext => {
                        let _ = session.TrySkipNextAsync();
                    }
                    LyricCommand::MediaPrev => {
                        let _ = session.TrySkipPreviousAsync();
                    }
                    LyricCommand::MediaSeek(sec) => {
                        let ns100 = (*sec * 10_000_000.0) as i64;
                        let _ = session.TryChangePlaybackPositionAsync(ns100);
                    }
                    _ => {}
                }
            }
        }
    }
}

fn find_active_lyrics(lines: &[LrcLine], current_sec: f64) -> (usize, String, String) {
    if lines.is_empty() {
        return (0, String::new(), String::new());
    }
    let mut idx = 0;
    for (i, line) in lines.iter().enumerate() {
        if line.time <= current_sec {
            idx = i;
        } else {
            break;
        }
    }
    let current_text = lines.get(idx).map(|l| l.text.clone()).unwrap_or_default();
    let next_text = lines.get(idx + 1).map(|l| l.text.clone()).unwrap_or_default();
    (idx, current_text, next_text)
}

fn format_time(sec: f64, dur: f64) -> String {
    let s_min = (sec / 60.0).floor() as i64;
    let s_sec = (sec % 60.0).floor() as i64;
    let d_min = (dur / 60.0).floor() as i64;
    let d_sec = (dur % 60.0).floor() as i64;
    format!("{:02}:{:02} / {:02}:{:02}", s_min, s_sec, d_min, d_sec)
}
