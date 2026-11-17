use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use crate::cdp::LrcLine;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LyricSourceInfo {
    pub provider: String,              // "kugou_krc", "netease", "apple_music", "lrclib"
    pub tier: u8,                      // 1 = word-by-word gradient, 2 = line-by-line bilingual, 3 = plain lrc
    pub resource_id: Option<String>,   // e.g. Kugou Hash, NetEase ID, ISRC
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SongCacheEntry {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub duration: Option<f64>,
    pub source: LyricSourceInfo,
    pub user_offset: i64,              // in milliseconds
    #[serde(default)]
    pub lyrics: Option<Vec<LrcLine>>,  // None if cleared by user
    pub updated_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CacheStats {
    pub count: usize,
    pub size_bytes: u64,
    pub size_formatted: String,
}

/// Resolves the unified cache directory (`./cache/` relative to exe or cwd)
pub fn get_cache_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let exe_cache = parent.join("cache");
            let _ = fs::create_dir_all(&exe_cache);
            return exe_cache;
        }
    }
    let fallback = PathBuf::from("cache");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

pub fn sanitize_video_id(video_id: &str) -> String {
    let s: String = video_id.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').collect();
    if s.is_empty() {
        "unknown_track".to_string()
    } else {
        s
    }
}

pub fn get_cache_file_path(video_id: &str) -> PathBuf {
    let safe_id = sanitize_video_id(video_id);
    get_cache_dir().join(format!("{}.json", safe_id))
}

pub fn load_cache(video_id: &str) -> Option<SongCacheEntry> {
    if video_id.trim().is_empty() {
        return None;
    }
    let path = get_cache_file_path(video_id);
    if !path.exists() {
        return None;
    }
    match fs::read_to_string(&path) {
        Ok(content) => match serde_json::from_str::<SongCacheEntry>(&content) {
            Ok(entry) => {
                println!("[Cache] Loaded cache for video_id '{}' (source: {}, tier: {}, offset: {}ms, has_lyrics: {})",
                    video_id, entry.source.provider, entry.source.tier, entry.user_offset, entry.lyrics.is_some());
                Some(entry)
            }
            Err(e) => {
                eprintln!("[Cache] Failed to parse JSON at {:?}: {}", path, e);
                None
            }
        },
        Err(e) => {
            eprintln!("[Cache] Failed to read file at {:?}: {}", path, e);
            None
        }
    }
}

pub fn save_cache(entry: &SongCacheEntry) -> Result<(), String> {
    if entry.video_id.trim().is_empty() {
        return Err("Cannot cache with empty video_id".to_string());
    }
    let path = get_cache_file_path(&entry.video_id);
    match serde_json::to_string_pretty(entry) {
        Ok(json) => match fs::write(&path, json) {
            Ok(_) => {
                println!("[Cache] Successfully saved cache for video_id '{}' -> {:?} (offset: {}ms, source: {})",
                    entry.video_id, path, entry.user_offset, entry.source.provider);
                Ok(())
            }
            Err(e) => {
                let err_msg = format!("Failed to write cache file {:?}: {}", path, e);
                eprintln!("[Cache] {}", err_msg);
                Err(err_msg)
            }
        },
        Err(e) => {
            let err_msg = format!("Failed to serialize cache entry: {}", e);
            eprintln!("[Cache] {}", err_msg);
            Err(err_msg)
        }
    }
}

pub fn delete_cache(video_id: &str) -> Result<(), String> {
    let path = get_cache_file_path(video_id);
    if path.exists() {
        match fs::remove_file(&path) {
            Ok(_) => {
                println!("[Cache] Deleted cache file for video_id '{}' -> {:?}", video_id, path);
                Ok(())
            }
            Err(e) => {
                let err_msg = format!("Failed to delete cache file {:?}: {}", path, e);
                eprintln!("[Cache] {}", err_msg);
                Err(err_msg)
            }
        }
    } else {
        Ok(())
    }
}

pub fn get_cache_stats() -> CacheStats {
    let dir = get_cache_dir();
    let mut count = 0;
    let mut size_bytes = 0u64;

    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            if let Ok(ft) = entry.file_type() {
                if ft.is_file() {
                    let path = entry.path();
                    if path.extension().and_then(|s| s.to_str()) == Some("json") {
                        count += 1;
                        if let Ok(meta) = entry.metadata() {
                            size_bytes += meta.len();
                        }
                    }
                }
            }
        }
    }

    let size_formatted = if size_bytes < 1024 {
        format!("{} B", size_bytes)
    } else if size_bytes < 1024 * 1024 {
        format!("{:.1} KB", size_bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", size_bytes as f64 / (1024.0 * 1024.0))
    };

    CacheStats {
        count,
        size_bytes,
        size_formatted,
    }
}

/// Clears the `lyrics` array from all cached tracks, but preserves `source` (provider & resource_id) and `user_offset`.
pub fn clear_lyrics_keep_sources() -> usize {
    let dir = get_cache_dir();
    let mut modified = 0;

    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(mut item) = serde_json::from_str::<SongCacheEntry>(&content) {
                        if item.lyrics.is_some() {
                            item.lyrics = None;
                            if let Ok(updated_json) = serde_json::to_string_pretty(&item) {
                                if fs::write(&path, updated_json).is_ok() {
                                    modified += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    println!("[Cache] Cleared lyrics for {} cached files while retaining sources and offsets.", modified);
    modified
}

/// Deletes all cache files completely.
pub fn clear_all_cache() -> usize {
    let dir = get_cache_dir();
    let mut deleted = 0;

    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if fs::remove_file(&path).is_ok() {
                    deleted += 1;
                }
            }
        }
    }
    println!("[Cache] Cleared all {} cache files.", deleted);
    deleted
}
