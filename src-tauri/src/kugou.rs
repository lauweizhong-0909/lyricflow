use base64::Engine;
use flate2::read::ZlibDecoder;
use reqwest::Client;
use std::io::Read;
use std::time::Duration;
use crate::cdp::{LrcLine, WordTiming};

const KRC_XOR_KEY: [u8; 16] = [
    0x40, 0x47, 0x61, 0x77, 0x5e, 0x32, 0x74, 0x47,
    0x51, 0x36, 0x31, 0x2d, 0xce, 0xd2, 0x6e, 0x69,
];

/// Decrypts a raw KRC byte array (starts with "krc1", XOR scrambled, and zlib compressed)
pub fn decrypt_krc(raw_bytes: &[u8]) -> Option<String> {
    if raw_bytes.len() < 4 || &raw_bytes[..4] != b"krc1" {
        return None;
    }
    let mut payload = raw_bytes[4..].to_vec();
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= KRC_XOR_KEY[i % 16];
    }
    let mut decoder = ZlibDecoder::new(&payload[..]);
    let mut decompressed = Vec::new();
    if decoder.read_to_end(&mut decompressed).is_ok() {
        String::from_utf8(decompressed).ok()
    } else {
        None
    }
}

use serde::Deserialize;

#[derive(Deserialize)]
struct KrcLanguagePayload {
    content: Option<Vec<KrcLanguageItem>>,
}

#[derive(Deserialize)]
struct KrcLanguageItem {
    #[serde(rename = "type")]
    item_type: Option<i32>,
    #[serde(rename = "lyricContent")]
    lyric_content: Option<Vec<Vec<String>>>,
}

/// Parses decrypted KRC string into standard LrcLine items with word-by-word timestamps
pub fn parse_krc_lyrics(content: &str) -> Vec<LrcLine> {
    let mut lines = Vec::new();
    let line_re = regex::Regex::new(r"^\[(\d+),(\d+)\](.*)$").unwrap();
    let word_re = regex::Regex::new(r"<(\d+),(\d+),\d*>([^<]*)").unwrap();

    let mut offset_ms: i64 = 0;
    let mut trans_map: Vec<String> = Vec::new();
    let mut romaji_map: Vec<String> = Vec::new();

    // 1. First pass: extract [language:...] tag with 1:1 line translation & romaji
    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("[language:") {
            if let Some(b64_str) = trimmed.strip_prefix("[language:").and_then(|s| s.strip_suffix("]")) {
                if let Ok(json_bytes) = base64::engine::general_purpose::STANDARD.decode(b64_str.trim()) {
                    if let Ok(lang_data) = serde_json::from_slice::<KrcLanguagePayload>(&json_bytes) {
                        if let Some(items) = lang_data.content {
                            let is_single = items.len() == 1;
                            for it in &items {
                                let t = it.item_type.unwrap_or(if is_single { 1 } else { -1 });
                                if t == 1 {
                                    if let Some(ref l_content) = it.lyric_content {
                                        trans_map = l_content
                                            .iter()
                                            .map(|tokens| tokens.join("").trim().to_string())
                                            .collect();
                                    }
                                } else if t == 0 {
                                    if let Some(ref l_content) = it.lyric_content {
                                        romaji_map = l_content
                                            .iter()
                                            .map(|tokens| tokens.join("").trim().to_string())
                                            .collect();
                                    }
                                }
                            }
                        }
                    }
                }
            }
            break;
        }
    }

    let mut krc_line_idx: usize = 0;

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if trimmed.starts_with("[offset:") {
            if let Some(val) = trimmed.strip_prefix("[offset:").and_then(|s| s.strip_suffix("]")) {
                if let Ok(v) = val.trim().parse::<i64>() {
                    offset_ms = v;
                }
            }
            continue;
        }

        if let Some(caps) = line_re.captures(trimmed) {
            let cur_idx = krc_line_idx;
            krc_line_idx += 1;

            let start_ms: i64 = caps.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
            let line_dur_ms: i64 = caps.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
            let body = caps.get(3).map(|m| m.as_str()).unwrap_or("");

            let adjusted_start_ms = (start_ms + offset_ms).max(0);
            let line_time = adjusted_start_ms as f64 / 1000.0;

            let mut words = Vec::new();
            let mut line_text = String::new();

            for w_cap in word_re.captures_iter(body) {
                let w_offset_ms: i64 = w_cap.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
                let w_dur_ms: i64 = w_cap.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
                let text = w_cap.get(3).map(|m| m.as_str()).unwrap_or("");

                if text.is_empty() {
                    continue;
                }

                let w_start_ms = adjusted_start_ms + w_offset_ms;
                let w_end_ms = w_start_ms + w_dur_ms;

                words.push(WordTiming {
                    text: text.to_string(),
                    start: w_start_ms as f64 / 1000.0,
                    end: w_end_ms as f64 / 1000.0,
                });
                line_text.push_str(text);
            }

            // Ensure the last word extends through the full singing duration of the line
            if line_dur_ms > 0 && !words.is_empty() {
                let line_end_sec = (adjusted_start_ms + line_dur_ms) as f64 / 1000.0;
                if let Some(last_w) = words.last_mut() {
                    if line_end_sec > last_w.end {
                        last_w.end = line_end_sec;
                    }
                }
            }

            if !line_text.is_empty() && !crate::cdp::is_metadata_or_credit_line(&line_text) {
                let trans_opt = trans_map.get(cur_idx).filter(|s| !s.is_empty()).cloned();
                let romaji_opt = romaji_map.get(cur_idx).filter(|s| !s.is_empty()).cloned();

                lines.push(LrcLine {
                    time: line_time,
                    text: line_text,
                    translation: trans_opt,
                    romaji: romaji_opt,
                    words: if !words.is_empty() { Some(words) } else { None },
                });
            }
        }
    }

    lines
}

/// Searches Kugou for character-by-character word-synced KRC lyrics with hash blacklist support
pub async fn search_kugou_krc(
    client: &Client,
    keyword: &str,
    expected_titles: &[&str],
    duration_sec: Option<f64>,
    skipped_hashes: &[String],
) -> Option<(Vec<LrcLine>, String)> {
    let clean_kw = keyword.trim();
    if clean_kw.is_empty() {
        return None;
    }

    // 1. Search song catalog
    let search_res = client
        .get("http://mobilecdn.kugou.com/api/v3/search/song")
        .query(&[
            ("format", "json"),
            ("keyword", clean_kw),
            ("page", "1"),
            ("pagesize", "10"),
        ])
        .header("User-Agent", "KuGou2012-7013-NewFormat")
        .timeout(Duration::from_millis(3500))
        .send()
        .await
        .ok()?;

    if !search_res.status().is_success() {
        return None;
    }

    let search_json: serde_json::Value = search_res.json().await.ok()?;
    let songs = search_json.get("data")?.get("info")?.as_array()?;
    if songs.is_empty() {
        return None;
    }

    // 1. Filter out skipped hashes and verify title match if expected_titles is provided
    let mut candidate_list: Vec<(&serde_json::Value, f64, &str)> = Vec::new();

    for song in songs {
        let hash = song.get("hash").and_then(|v| v.as_str()).unwrap_or("");
        let song_dur = song.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let s_name = song.get("songname").and_then(|v| v.as_str()).unwrap_or("");
        let f_name = song.get("filename").and_then(|v| v.as_str()).unwrap_or("");

        if hash.is_empty() || skipped_hashes.iter().any(|sh| sh == hash) {
            continue;
        }

        if !expected_titles.is_empty() {
            let matched_any = expected_titles.iter().any(|target| {
                let clean_target = target.trim();
                !clean_target.is_empty() && (
                    crate::lang::is_title_match(clean_target, s_name) ||
                    crate::lang::is_title_match(clean_target, f_name)
                )
            });
            if !matched_any {
                continue; // Skip candidates that don't match any accepted title
            }
        }

        candidate_list.push((song, song_dur, hash));
    }

    if candidate_list.is_empty() {
        if !expected_titles.is_empty() {
            println!("[Kugou] ⚠️ None of the {} Kugou results matched expected titles {:?}", songs.len(), expected_titles);
        }
        return None;
    }

    // 2. From title-matched candidates, select best matching candidate by duration
    let mut best_hash = "";
    let mut best_dur_sec = 0.0;

    if let Some(target_dur) = duration_sec.filter(|&d| d > 10.0) {
        let mut min_diff = f64::INFINITY;
        for &(_, song_dur, hash) in &candidate_list {
            let diff = (song_dur - target_dur).abs();
            if diff < min_diff {
                min_diff = diff;
                best_hash = hash;
                best_dur_sec = song_dur;
            }
        }
        if min_diff > 10.5 {
            println!("[Kugou] ⚠️ Best candidate duration mismatch ({:.1}s vs target {:.1}s, diff {:.1}s > 10.5s limit). Rejecting.", best_dur_sec, target_dur, min_diff);
            return None;
        }
    } else if let Some(&(_, song_dur, hash)) = candidate_list.first() {
        best_hash = hash;
        best_dur_sec = song_dur;
    }

    if best_hash.is_empty() {
        return None;
    }

    let dur_ms = (best_dur_sec * 1000.0) as i64;

    // 2. Query KRC candidate list
    let krc_search_url = format!(
        "http://krcs.kugou.com/search?ver=1&man=yes&client=mobi&keyword=&duration={}&hash={}",
        dur_ms, best_hash
    );

    let krc_search_res = client
        .get(&krc_search_url)
        .header("User-Agent", "KuGou2012-7013-NewFormat")
        .timeout(Duration::from_millis(3000))
        .send()
        .await
        .ok()?;

    if !krc_search_res.status().is_success() {
        return None;
    }

    let krc_meta: serde_json::Value = krc_search_res.json().await.ok()?;
    let candidates = krc_meta.get("candidates")?.as_array()?;
    if candidates.is_empty() {
        return None;
    }

    // Extract first candidate id & accesskey
    let first = &candidates[0];
    let krc_id = first.get("id").and_then(|v| v.as_str())?;
    let accesskey = first.get("accesskey").and_then(|v| v.as_str())?;

    // 3. Download encrypted KRC
    let dl_url = format!(
        "http://krcs.kugou.com/download?ver=1&client=mobi&id={}&accesskey={}&fmt=krc",
        krc_id, accesskey
    );

    let dl_res = client
        .get(&dl_url)
        .header("User-Agent", "KuGou2012-7013-NewFormat")
        .timeout(Duration::from_millis(3500))
        .send()
        .await
        .ok()?;

    if !dl_res.status().is_success() {
        return None;
    }

    let dl_json: serde_json::Value = dl_res.json().await.ok()?;
    let b64_content = dl_json.get("content").and_then(|v| v.as_str())?;
    let raw_krc_bytes = base64::engine::general_purpose::STANDARD
        .decode(b64_content)
        .ok()?;

    // 4. Decrypt and parse into LrcLine
    let decrypted_text = decrypt_krc(&raw_krc_bytes)?;
    let parsed_lines = parse_krc_lyrics(&decrypted_text);

    if parsed_lines.is_empty() {
        None
    } else {
        Some((parsed_lines, best_hash.to_string()))
    }
}
