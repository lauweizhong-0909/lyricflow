use reqwest::Client;
use std::time::Duration;

/// Probes Better Lyrics official API for cached Apple Music Syllable TTML lyrics.
/// Returns raw TTML string if hit (200 OK), or None if 401/404/miss.
pub async fn search_better_lyrics_ttml(
    client: &Client,
    artist: &str,
    title: &str,
) -> Option<String> {
    let clean_artist = artist.trim();
    let clean_title = title.trim();
    if clean_title.is_empty() {
        return None;
    }

    let resp = client
        .get("https://api.betterlyrics.org/getLyrics")
        .query(&[("a", clean_artist), ("s", clean_title)])
        .header("User-Agent", "YouTubeMusicLyricsOverlay/0.2")
        .timeout(Duration::from_millis(2500))
        .send()
        .await
        .ok()?;

    if resp.status().is_success() {
        let json: serde_json::Value = resp.json().await.ok()?;
        let lyrics_xml = json.get("lyrics").and_then(|v| v.as_str())?;
        if lyrics_xml.contains("<tt") && lyrics_xml.contains("</tt>") {
            return Some(lyrics_xml.to_string());
        }
    }

    None
}
