use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::collections::HashMap;
use crate::cdp::LrcLine;

static TITLE_ARTIST_INDEX: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();

fn get_index() -> &'static RwLock<HashMap<String, String>> {
    TITLE_ARTIST_INDEX.get_or_init(|| {
        let map = build_title_artist_index();
        RwLock::new(map)
    })
}

pub fn normalize_track_key(title: &str, artist: &str) -> String {
    let clean = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let t = clean(title);
    let a = clean(artist);
    if a.is_empty() {
        t
    } else {
        format!("{}___{}", t, a)
    }
}

pub fn build_title_artist_index() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let dir = get_cache_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(item) = serde_json::from_str::<SongCacheEntry>(&content) {
                        if !item.video_id.is_empty() && !item.title.is_empty() {
                            let key = normalize_track_key(&item.title, &item.artist);
                            map.insert(key, item.video_id.clone());
                            let title_only = normalize_track_key(&item.title, "");
                            map.entry(title_only).or_insert_with(|| item.video_id.clone());
                        }
                    }
                }
            }
        }
    }
    println!("[Cache] 🗂️ Built dual-key index with {} entries from local cache files.", map.len());
    map
}

pub fn load_cache_by_title_artist(title: &str, artist: &str) -> Option<SongCacheEntry> {
    if title.trim().is_empty() {
        return None;
    }
    let key = normalize_track_key(title, artist);
    let matched_id = {
        let index = get_index().read().ok()?;
        index.get(&key).cloned().or_else(|| {
            let title_only = normalize_track_key(title, "");
            index.get(&title_only).cloned()
        })
    };

    if let Some(id) = matched_id {
        if let Some(entry) = load_cache(&id) {
            println!("[Cache] 🎯 Hit dual-key index for '{} - {}' -> loaded cache '{}'", title, artist, id);
            return Some(entry);
        }
    }

    // Secondary scan across cache folder in case of slight title variations
    let dir = get_cache_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(item) = serde_json::from_str::<SongCacheEntry>(&content) {
                        if crate::lang::is_title_match(&item.title, title) {
                            let match_artist = artist.is_empty() 
                                || item.artist.is_empty() 
                                || item.artist.to_lowercase().contains(&artist.to_lowercase()) 
                                || artist.to_lowercase().contains(&item.artist.to_lowercase());
                            if match_artist {
                                if let Ok(mut idx) = get_index().write() {
                                    idx.insert(key, item.video_id.clone());
                                }
                                println!("[Cache] 🎯 Title match found for '{} - {}' -> loaded cache '{}'", title, artist, item.video_id);
                                return Some(item);
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

/// Resolves real YouTube Music video_id by searching YouTube Music InnerTube and standard search
pub async fn resolve_youtube_video_id(title: &str, artist: &str) -> Option<String> {
    if title.trim().is_empty() {
        return None;
    }
    let query = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{} {}", title, artist)
    };

    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build() {
        Ok(c) => c,
        Err(_) => return None,
    };

    // 1. YouTube Music InnerTube search API (Public, high accuracy)
    let body = serde_json::json!({
        "query": query,
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20230522.01.00",
                "hl": "en"
            }
        }
    });

    if let Ok(resp) = client.post("https://music.youtube.com/youtubei/v1/search")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
    {
        if let Ok(text) = resp.text().await {
            if let Some(pos) = text.find("\"videoId\":\"") {
                let after = &text[pos + 11..];
                if let Some(end) = after.find('"') {
                    let vid = &after[..end];
                    if vid.len() == 11 {
                        println!("[YTM Resolver] 🎯 Resolved YouTube Music video_id '{}' for '{} - {}'", vid, title, artist);
                        return Some(vid.to_string());
                    }
                }
            }
        }
    }

    // 2. Fallback to standard YouTube search
    if let Ok(resp) = client.get("https://www.youtube.com/results")
        .query(&[("search_query", &query)])
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .send()
        .await
    {
        if let Ok(text) = resp.text().await {
            if let Some(pos) = text.find("\"videoId\":\"") {
                let after = &text[pos + 11..];
                if let Some(end) = after.find('"') {
                    let vid = &after[..end];
                    if vid.len() == 11 {
                        println!("[YTM Resolver] 🎯 Resolved YouTube HTML video_id '{}' for '{} - {}'", vid, title, artist);
                        return Some(vid.to_string());
                    }
                }
            }
        }
    }

    None
}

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
                if !entry.title.is_empty() {
                    let key = normalize_track_key(&entry.title, &entry.artist);
                    if let Ok(mut idx) = get_index().write() {
                        idx.insert(key, entry.video_id.clone());
                        let title_only = normalize_track_key(&entry.title, "");
                        idx.entry(title_only).or_insert_with(|| entry.video_id.clone());
                    }
                }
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
