use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rand::Rng;
use rsa::BigUint;
use serde::{Deserialize, Serialize};

type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;

const PRESET_KEY: &[u8; 16] = b"0CoJUm6Qyw8W8jud";
const IV: &[u8; 16] = b"0102030405060708";
const PUBLIC_KEY_MODULUS: &str = "e0b509f6259df8642dbc35662901477df22677ec152b5ff68ace615bb7b725152b3ab17a876aea8a5aa76d2e417629ec4ee341f56135fccf695280104e0312ecbda92557c93870114af6c9d05c4f7f0c3685b7a46bee255932575cce10b424d813cfe4875d3e82047b97ddef52741d546b8e289dc6935b3ece0462db0a22b8e7";
const PUBLIC_KEY_EXPONENT: &str = "010001";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeteaseLyricResult {
    pub id: i64,
    pub source: String,
    #[serde(rename = "trackName")]
    pub track_name: String,
    #[serde(rename = "artistName")]
    pub artist_name: String,
    #[serde(rename = "syncedLyrics")]
    pub synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    pub plain_lyrics: Option<String>,
    pub translation: Option<String>,
    pub romaji: Option<String>,
}

fn aes_encrypt_cbc(data: &[u8], key: &[u8], iv: &[u8]) -> Vec<u8> {
    let cipher = Aes128CbcEnc::new(key.into(), iv.into());
    cipher.encrypt_padded_vec_mut::<Pkcs7>(data)
}

fn rsa_encrypt(secret_key: &[u8]) -> String {
    let n = BigUint::parse_bytes(PUBLIC_KEY_MODULUS.as_bytes(), 16).unwrap();
    let e = BigUint::parse_bytes(PUBLIC_KEY_EXPONENT.as_bytes(), 16).unwrap();
    let mut reversed = secret_key.to_vec();
    reversed.reverse();
    let m = BigUint::from_bytes_be(&reversed);
    let c = m.modpow(&e, &n);
    let hex = format!("{:0256x}", c);
    hex
}

pub fn weapi_encrypt(text: &str) -> (String, String) {
    let mut rng = rand::thread_rng();
    let base62 = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut secret_key = [0u8; 16];
    for b in secret_key.iter_mut() {
        *b = base62[rng.gen_range(0..62)];
    }

    let first = aes_encrypt_cbc(text.as_bytes(), PRESET_KEY, IV);
    let first_b64 = BASE64.encode(&first);
    let second = aes_encrypt_cbc(first_b64.as_bytes(), &secret_key, IV);
    let params = BASE64.encode(&second);
    let enc_sec_key = rsa_encrypt(&secret_key);

    (params, enc_sec_key)
}

fn url_encode(input: &str) -> String {
    let mut encoded = String::new();
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b'.' || byte == b'~' {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{:02X}", byte));
        }
    }
    encoded
}

pub async fn search_netease_by_keyword(
    client: &reqwest::Client,
    keyword: &str,
    expected_titles: &[&str],
    duration_sec: Option<f64>,
    skipped_ids: &[i64],
) -> Result<Option<NeteaseLyricResult>, String> {
    let kw = keyword.trim();
    if kw.is_empty() {
        return Ok(None);
    }

    // ── 1. 优先尝试移动端无风控网关 interface.music.163.com (免滑块拦截 -462) ──
    let mut all_songs_val: Option<serde_json::Value> = None;
    let interface_url = format!(
        "http://interface.music.163.com/api/v1/search/get?s={}&type=1&limit=10",
        url_encode(kw)
    );

    if let Ok(resp) = client
        .get(&interface_url)
        .header("User-Agent", "Mozilla/5.0 (iPhone; CPU iPhone OS 16_6 like Mac OS X) AppleWebKit/605.1.15")
        .timeout(std::time::Duration::from_millis(3500))
        .send()
        .await
    {
        if let Ok(json_val) = resp.json::<serde_json::Value>().await {
            if let Some(songs) = json_val["result"]["songs"].as_array() {
                if !songs.is_empty() {
                    all_songs_val = Some(json_val);
                }
            }
        }
    }

    // ── 2. 若移动端网关未返回，自动回退到标准 WEAPI 加密搜索 ──
    if all_songs_val.is_none() {
        let query_obj = serde_json::json!({
            "s": kw,
            "type": 1,
            "limit": 10,
            "offset": 0,
            "total": true,
            "csrf_token": ""
        });

        let (params, enc_sec_key) = weapi_encrypt(&query_obj.to_string());
        let form_params = [("params", params), ("encSecKey", enc_sec_key)];

        if let Ok(resp) = client
            .post("https://music.163.com/weapi/search/get")
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
            .header("Referer", "https://music.163.com")
            .header("Cookie", "os=pc; __remember_me=true; appver=2.9.7")
            .form(&form_params)
            .timeout(std::time::Duration::from_millis(3500))
            .send()
            .await
        {
            if let Ok(json_val) = resp.json::<serde_json::Value>().await {
                if let Some(songs) = json_val["result"]["songs"].as_array() {
                    if !songs.is_empty() {
                        all_songs_val = Some(json_val);
                    }
                }
            }
        }
    }

    let json_val = match all_songs_val {
        Some(v) => v,
        None => return Ok(None),
    };

    let all_songs = match json_val["result"]["songs"].as_array() {
        Some(s) if !s.is_empty() => s,
        _ => return Ok(None),
    };

    // 过滤已被用户跳过的歌曲 ID
    let mut candidate_songs: Vec<&serde_json::Value> = all_songs
        .iter()
        .filter(|s| {
            let id = s["id"].as_i64().unwrap_or(0);
            id != 0 && !skipped_ids.contains(&id)
        })
        .collect();

    if candidate_songs.is_empty() {
        return Ok(None);
    }

    // 标题相似度校验：如果提供了 expected_titles，过滤掉完全不相关的歌曲
    if !expected_titles.is_empty() {
        let title_matched: Vec<&serde_json::Value> = candidate_songs
            .iter()
            .filter(|s| {
                let name = s["name"].as_str().unwrap_or("");
                expected_titles.iter().any(|target| {
                    let clean_target = target.trim();
                    !clean_target.is_empty() && crate::lang::is_title_match(clean_target, name)
                })
            })
            .copied()
            .collect();
        if !title_matched.is_empty() {
            candidate_songs = title_matched;
        } else {
            println!("[Netease] ⚠️ None of the {} search results matched expected titles {:?}", candidate_songs.len(), expected_titles);
            return Ok(None);
        }
    }

    // 时长智能匹配：优先寻找误差 ≤ 10.5s 内的最佳歌曲，避免因 MV 前奏差异被误杀
    let best_song = if let Some(target_dur) = duration_sec.filter(|&d| d > 10.0) {
        let mut best: Option<&serde_json::Value> = None;
        let mut min_diff = f64::INFINITY;
        for song in &candidate_songs {
            let song_dur = song["dt"].as_f64()
                .or_else(|| song["duration"].as_f64())
                .map(|d| d / 1000.0)
                .unwrap_or(0.0);
            if song_dur > 0.0 {
                let diff = (song_dur - target_dur).abs();
                if diff < min_diff {
                    min_diff = diff;
                    best = Some(song);
                }
            }
        }
        if min_diff <= 10.5 {
            best
        } else {
            println!("[Netease] ⚠️ Candidate duration mismatch (min diff {:.1}s > 10.5s limit). Rejecting.", min_diff);
            None
        }
    } else {
        candidate_songs.first().copied()
    };

    let best_song = match best_song {
        Some(s) => s,
        None => return Ok(None),
    };

    let song_id = best_song["id"].as_i64().unwrap_or(0);
    if song_id == 0 {
        return Ok(None);
    }

    let track_name = best_song["name"].as_str().unwrap_or("").to_string();
    let artist_name = best_song["ar"]
        .as_array()
        .or_else(|| best_song["artists"].as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();

    println!("[Netease] Checking: \"{}\" by {} (ID: {})", track_name, artist_name, song_id);

    // 优先通过免拦截接口拉取歌词与双轨翻译/罗马音
    let lyric_url = format!(
        "http://interface.music.163.com/api/song/lyric?id={}&lv=1&tv=1&rv=1",
        song_id
    );
    let mut lyric_json_opt: Option<serde_json::Value> = None;

    if let Ok(resp) = client
        .get(&lyric_url)
        .header("User-Agent", "Mozilla/5.0 (iPhone; CPU iPhone OS 16_6 like Mac OS X) AppleWebKit/605.1.15")
        .timeout(std::time::Duration::from_millis(3500))
        .send()
        .await
    {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            if json["lrc"]["lyric"].as_str().map(|s| !s.trim().is_empty()).unwrap_or(false) {
                lyric_json_opt = Some(json);
            }
        }
    }

    // 备用 WEAPI 歌词检索
    if lyric_json_opt.is_none() {
        let lyric_query = serde_json::json!({
            "id": song_id,
            "lv": -1,
            "tv": -1,
            "rv": -1,
            "kv": -1
        });
        let (lyric_params, lyric_enc_sec) = weapi_encrypt(&lyric_query.to_string());
        let lyric_form = [("params", lyric_params), ("encSecKey", lyric_enc_sec)];

        if let Ok(lyric_resp) = client
            .post("https://music.163.com/weapi/song/lyric")
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
            .header("Referer", "https://music.163.com")
            .header("Cookie", "os=pc; __remember_me=true; appver=2.9.7")
            .form(&lyric_form)
            .timeout(std::time::Duration::from_millis(3500))
            .send()
            .await
        {
            if let Ok(json) = lyric_resp.json::<serde_json::Value>().await {
                lyric_json_opt = Some(json);
            }
        }
    }

    if let Some(lyric_json) = lyric_json_opt {
        let synced_lyrics = lyric_json["lrc"]["lyric"].as_str().map(|s| s.to_string());
        let translation = lyric_json["tlyric"]["lyric"].as_str().map(|s| s.to_string());
        let romaji = lyric_json["romalrc"]["lyric"].as_str().map(|s| s.to_string());

        if let Some(lrc) = synced_lyrics {
            if !lrc.trim().is_empty() {
                return Ok(Some(NeteaseLyricResult {
                    id: song_id,
                    source: "netease".to_string(),
                    track_name,
                    artist_name,
                    synced_lyrics: Some(lrc),
                    plain_lyrics: None,
                    translation,
                    romaji,
                }));
            }
        }
    }

    Ok(None)
}
