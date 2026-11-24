use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

static CDP_ID: AtomicI64 = AtomicI64::new(1);
pub static SEARCH_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub enum LyricCommand {
    ForceNetease,
    ForceLrclib,
    NextLyrics,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    MediaSeek(f64),
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct ChromeTarget {
    pub id: String,
    pub title: Option<String>,
    pub url: Option<String>,
    #[serde(rename = "type")]
    pub target_type: Option<String>,
    #[serde(rename = "webSocketDebuggerUrl")]
    pub web_socket_debugger_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WordTiming {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LrcLine {
    pub time: f64,
    pub text: String,
    pub translation: Option<String>,
    pub romaji: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<WordTiming>>,
}

pub fn format_lyric_line(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_lowercase();
    if lower == "instrumental"
        || lower == "music"
        || lower == "间奏"
        || lower == "演奏"
        || lower == "interlude"
        || lower == "[music]"
        || lower == "(music)"
        || lower == "[间奏]"
        || lower == "(间奏)"
        || lower == "🎵"
        || lower == "♪"
    {
        return "♪".to_string();
    }
    trimmed.to_string()
}

pub fn clean_track_name(title: &str) -> String {
    let mut t = title.to_string();

    // ── Phase 0: Unwrap outer quotation marks and Japanese title brackets ─
    let trimmed = t.trim();
    if (trimmed.starts_with('『') && trimmed.ends_with('』'))
        || (trimmed.starts_with('「') && trimmed.ends_with('」'))
        || (trimmed.starts_with('“') && trimmed.ends_with('”'))
        || (trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
    {
        if let Some(first_char) = trimmed.chars().next() {
            if let Some(last_char) = trimmed.chars().last() {
                let inner = trimmed[first_char.len_utf8()..trimmed.len() - last_char.len_utf8()].trim();
                if !inner.is_empty() {
                    t = inner.to_string();
                }
            }
        }
    }

    // ── Phase 1: Strip leading bracket metadata tags (e.g. 【MV】, 【3DMV】, 【プロセカ】) ──
    if let Ok(re) = regex::Regex::new(r"^(?:\s*[\u{3010}\u{ff3b}\[][^\]\u{3011}\u{ff3d}]*[\u{3011}\u{ff3d}\]]\s*)+") {
        let stripped = re.replace_all(&t, "").trim().to_string();
        if !stripped.is_empty() {
            t = stripped;
        }
    }

    // ── Phase 2: Strip full-width brackets anywhere ──────────────────────
    // 1. Full-width parentheses （…）
    if let Ok(re) = regex::Regex::new(r"\s*\u{ff08}[^\u{ff09}]*\u{ff09}\s*") {
        let stripped = re.replace_all(&t, " ").trim().to_string();
        if !stripped.is_empty() {
            t = stripped;
        }
    }
    // 2. 【…】 anywhere (only if not whole string)
    if let Ok(re) = regex::Regex::new(r"\s*\u{3010}[^\u{3011}]*\u{3011}\s*") {
        let stripped = re.replace_all(&t, " ").trim().to_string();
        if !stripped.is_empty() {
            t = stripped;
        }
    }

    // ── Phase 3: Strip ASCII parentheses/brackets with metadata ──────────
    // 3a. Parentheses with Japanese/CJK metadata markers
    if let Ok(re) = regex::Regex::new(r"\s*\([^)]*[\u{ff1b}\u{300e}\u{300f}\u{300c}\u{300d}\u{300a}\u{300b}][^)]*\)\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // 3b. Parentheses with common metadata keywords
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\(\s*(?:prod\.?|composed|arranged|written|music|lyrics)\s+by\b[^)]*\)\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // 3c. Parentheses with 歌ってみた, うたってみた, 弾いてみた, etc.
    if let Ok(re) = regex::Regex::new(r"\s*\(\s*[^)]*(?:歌ってみた|うたってみた|弾いてみた|踊ってみた|叩いてみた|演奏してみた|カバー)[^)]*\)\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // 3d. Square brackets with PV, MV, 付き, Full, Short markers
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\[[^\]]*(?:PV|MV|付き|Full|Short|ver\.|Ver\.|VER)[^\]]*\]\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // 3e. Square brackets with common English metadata
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\[\s*(?:Official\s+)?(?:Music\s+)?(?:Video|MV|M/V|Audio|Lyric\s*Video|Visualizer|Lyrics?|HD|HQ|4K|1080p|60fps)\s*\]\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }

    // ── Phase 4: Strip separators and trailing credits ───────────────────
    // 4. Pipe separator
    if let Ok(re) = regex::Regex::new(r"\s*\|.*$") {
        t = re.replace_all(&t, "").trim().to_string();
    }
    // 5. Slash separator — trailing artist credits
    if let Ok(re) = regex::Regex::new(r"\s*[/\u{ff0f}]\s*.+$") {
        t = re.replace_all(&t, "").trim().to_string();
    }
    // 6. " - " or " – " or " — " followed by common credit patterns
    if let Ok(re) = regex::Regex::new(r"(?i)\s*[-\u{2013}\u{2014}]\s*(?:Covered|Cover|Sang|Sung|Performed|Remix|Reloaded)\s+by\b.+$") {
        t = re.replace_all(&t, "").trim().to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?i)\s*[-\u{2013}\u{2014}]\s*(?:歌：|歌:).+$") {
        t = re.replace_all(&t, "").trim().to_string();
    }

    // ── Phase 5: Strip feat/with/collab credits ──────────────────────────
    // 7. (feat. X), (ft. X), (with X), (duet with X)
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\(\s*(?:feat\.?|ft\.?|with|duet\s+with|starring)\s+[^)]*\)\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // Same but with square brackets
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\[\s*(?:feat\.?|ft\.?|with)\s+[^\]]*\]\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // Inline feat/ft without brackets
    if let Ok(re) = regex::Regex::new(r"(?i)\s*(?:feat\.?|ft\.)\s*.+$") {
        t = re.replace_all(&t, "").trim().to_string();
    }

    // ── Phase 6: Strip cover/version labels ──────────────────────────────
    // 8. Trailing "COVER", "カバー" label
    if let Ok(re) = regex::Regex::new(r"(?i)\s+(?:COVER|カバー)\s*$") {
        t = re.replace_all(&t, "").trim().to_string();
    }
    // 9. " - Covered by X"
    if let Ok(re) = regex::Regex::new(r"(?i)\s*[-\u{2013}\u{2014}]\s*[Cc]over(?:ed)?\s+by\s*.+$") {
        t = re.replace_all(&t, "").trim().to_string();
    }
    // 10. "(Covered by X)" or "(Cover)"
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\(\s*[Cc]over(?:ed)?\s*(?:by\s*.+?)?\s*\)\s*$") {
        t = re.replace_all(&t, "").trim().to_string();
    }

    // ── Phase 7: Strip version/arrangement suffixes ──────────────────────
    // 11. Version suffixes
    if let Ok(re) = regex::Regex::new(r"(?i)\s*-?\s*Reloaded\s*-?\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?i)\s+(?:piano|acoustic|jazz|orchestra|symphonic|rock|EDM|lo-?fi|8-?bit)\s+(?:ver\.?|version|arrange(?:ment)?)\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\(\s*(?:piano|acoustic|jazz|orchestra|symphonic|rock|EDM|lo-?fi|8-?bit)\s*(?:ver\.?|version|arrange(?:ment)?)?\s*\)\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\[\s*(?:piano|acoustic|jazz|orchestra|symphonic|rock|EDM|lo-?fi|8-?bit)\s*(?:ver\.?|version|arrange(?:ment)?)?\s*\]\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // 12. Generic "(ver. X)"
    if let Ok(re) = regex::Regex::new(r"(?i)\s*\(\s*ver\.?\s*[^)]*\)\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }

    // ── Phase 8: Strip YouTube video suffixes ────────────────────────────
    // 13. Bracketed or unbracketed video type labels at end
    if let Ok(re) = regex::Regex::new(r"(?i)\s*[\(\[\{]?\s*(?:Official\s+)?(?:Music\s+)?(?:Video|MV|M/V|Audio|Lyric\s*Video|Visualizer)\s*[\)\]\}]?\s*$") {
        t = re.replace_all(&t, "").trim().to_string();
    }
    // 14. Standalone labels at end
    if let Ok(re) = regex::Regex::new(r"(?i)\s+(?:Official\s+Music\s+Video|Official\s+Video|Music\s+Video|MV|PV|3DMV|Audio|AMV|MAD)\s*$") {
        t = re.replace_all(&t, "").trim().to_string();
    }
    // 15. Bracketed genre/type labels
    if let Ok(re) = regex::Regex::new(r"(?i)\s*[\(\[\{]\s*(?:Live|Acoustic|Original\s+Version|Instrumental|Inst\.?|Remix|Cover|Karaoke|Off\s*Vocal|TV\s*Size|Game\s*Size|Movie\s*Size|Full\s*Size|Short\s*Size)\s*[\)\]\}]\s*$") {
        t = re.replace_all(&t, "").trim().to_string();
    }

    // ── Phase 9: Strip utaite/cover specific patterns ────────────────────
    // 16. Japanese cover markers anywhere
    if let Ok(re) = regex::Regex::new(r"\s*(?:歌ってみた|うたってみた|弾いてみた|踊ってみた|叩いてみた|演奏してみた)\s*") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // 17. Leading "XX cover" or "XX が歌う" patterns
    if let Ok(re) = regex::Regex::new(r"^.*?\s+(?:が歌う|が歌った|を歌ってみた)\s*") {
        t = re.replace_all(&t, "").trim().to_string();
    }

    // ── Phase 10: Final cleanup ──────────────────────────────────────────
    // 18. Collapse multiple spaces
    if let Ok(re) = regex::Regex::new(r"\s{2,}") {
        t = re.replace_all(&t, " ").trim().to_string();
    }
    // 19. Strip leading/trailing dashes or dots left by removals
    if let Ok(re) = regex::Regex::new(r"^[\s\-\u{2013}\u{2014}.·]+|[\s\-\u{2013}\u{2014}.·]+$") {
        t = re.replace_all(&t, "").trim().to_string();
    }

    // Return cleaned string; fall back to original if cleaning emptied it
    let result = t.trim().to_string();
    if result.is_empty() { title.to_string() } else { result }
}

pub fn is_metadata_or_credit_line(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return true;
    }
    let lower = t.to_lowercase();

    // 1. Strip punctuation to check bare content
    let bare = lower.trim_matches(|c: char| c.is_ascii_punctuation() || "（）()[]{}【】「」『』·.•…~— -_".contains(c)).trim();

    // 2. Pure symbol lines (e.g. "...", "---", "♪", "🎵", "~~~")
    if bare.is_empty() || bare == "♪" || bare == "🎵" {
        return true;
    }

    // 3. Interlude filler spam keywords (Chinese, Japanese, Korean, English)
    let interlude_bare_keywords = [
        "间奏", "间奏中", "间奏独白", "间奏伴奏", "伴奏", "前奏", "尾奏", "独奏",
        "吉他独奏", "小提琴独奏", "钢琴独奏", "二胡独奏", "古筝独奏", "萨克斯独奏", "笛子独奏", "纯音乐", "请欣赏", "准备开唱",
        "間奏", "間奏中", "後奏", "ギターソロ",
        "간주", "간주중", "전주", "후주",
        "music", "solo", "guitar solo", "instrumental", "interlude", "bgm", "intro", "outro",
    ];

    for kw in &interlude_bare_keywords {
        if bare == *kw {
            return true;
        }
    }

    let credit_keywords = [
        "作词", "作曲", "编曲", "制作人", "监制", "混音", "母带", "企划", "吉他", "贝斯", "键盘",
        "录音", "合声", "和声", "出品", "发行", "纯音乐", "歌词提供", "歌词贡献", "翻译贡献", "动态歌词",
        "作詞", "編曲", "歌：", "唄：", "演奏", "イラスト", "動画", "調声", "作画", "原画",
        "작사", "작곡", "편곡", "기획사", "보컬",
        "lyrics by", "composed by", "arranged by", "produced by", "mixed by", "mastered by",
        "recorded by", "written by", "vocals by", "vocal by", "music by", "instrumental",
        "qq音乐", "网易云音乐", "酷狗音乐", "酷我音乐"
    ];

    for kw in &credit_keywords {
        if lower.contains(kw) {
            if lower.contains(':') || lower.contains('：') || lower.starts_with(kw) || t.starts_with(kw) {
                return true;
            }
        }
    }

    if let Ok(re_short) = regex::Regex::new(r"^(?:词|曲|编|唱|原唱|翻唱|混音|录音|和声|吉他|贝斯|鼓)[：:]\s*.+$") {
        if re_short.is_match(t) {
            return true;
        }
    }

    false
}

pub fn parse_lrc(main_lrc: &str, trans_lrc: Option<&str>, romaji_lrc: Option<&str>) -> Vec<LrcLine> {
    let parse_single = |text: &str| -> Vec<(f64, String)> {
        let mut list = Vec::new();
        let Ok(re) = regex::Regex::new(r"\[(\d+):(\d+)(?:\.(\d+))?\]") else {
            return list;
        };

        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut timestamps = Vec::new();
            for cap in re.captures_iter(line) {
                let min: f64 = cap[1].parse().unwrap_or(0.0);
                let sec: f64 = cap[2].parse().unwrap_or(0.0);
                let ms: f64 = cap.get(3).map_or(0.0, |m| {
                    let mut s = m.as_str().to_string();
                    while s.len() < 3 {
                        s.push('0');
                    }
                    s[..3].parse().unwrap_or(0.0)
                });
                timestamps.push(min * 60.0 + sec + ms / 1000.0);
            }
            let text_clean = re.replace_all(line, "").trim().to_string();
            if !text_clean.is_empty() && !is_metadata_or_credit_line(&text_clean) {
                for t in timestamps {
                    list.push((t, text_clean.clone()));
                }
            }
        }
        list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        list
    };

    let main_list = parse_single(main_lrc);
    if main_list.is_empty() {
        return Vec::new();
    }

    let mut lines: Vec<LrcLine> = main_list
        .into_iter()
        .map(|(time, text)| LrcLine {
            time,
            text,
            translation: None,
            romaji: None,
            words: None,
        })
        .collect();

    align_secondary_lyrics(&mut lines, trans_lrc, romaji_lrc);
    lines
}

fn parse_ttml_time(s: &str) -> f64 {
    let s = s.trim();
    if s.contains(':') {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() == 2 {
            let m: f64 = parts[0].parse().unwrap_or(0.0);
            let sec: f64 = parts[1].parse().unwrap_or(0.0);
            m * 60.0 + sec
        } else if parts.len() == 3 {
            let h: f64 = parts[0].parse().unwrap_or(0.0);
            let m: f64 = parts[1].parse().unwrap_or(0.0);
            let sec: f64 = parts[2].parse().unwrap_or(0.0);
            h * 3600.0 + m * 60.0 + sec
        } else {
            0.0
        }
    } else {
        s.parse::<f64>().unwrap_or(0.0)
    }
}

pub fn parse_ttml_lyrics(ttml_text: &str) -> Vec<LrcLine> {
    let mut lines = Vec::new();
    let Ok(p_re) = regex::Regex::new(r#"(?s)<p\b[^>]*\bbegin=["']([^"']+)["'][^>]*\bend=["']([^"']+)["'][^>]*>(.*?)</p>"#) else {
        return lines;
    };
    let Ok(span_re) = regex::Regex::new(r#"(?s)<span\b[^>]*\bbegin=["']([^"']+)["'][^>]*\bend=["']([^"']+)["'][^>]*>(.*?)</span>"#) else {
        return lines;
    };
    let Ok(tag_re) = regex::Regex::new(r"<[^>]+>") else {
        return lines;
    };

    for p_cap in p_re.captures_iter(ttml_text) {
        let p_start = parse_ttml_time(&p_cap[1]);
        let inner = &p_cap[3];

        let mut words = Vec::new();
        for s_cap in span_re.captures_iter(inner) {
            let w_start = parse_ttml_time(&s_cap[1]);
            let w_end = parse_ttml_time(&s_cap[2]);
            let w_text = tag_re.replace_all(&s_cap[3], "").trim().to_string();
            if !w_text.is_empty() {
                words.push(WordTiming {
                    text: w_text,
                    start: w_start,
                    end: w_end,
                });
            }
        }

        let full_text = if !words.is_empty() {
            words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join("")
        } else {
            tag_re.replace_all(inner, "").trim().to_string()
        };

        if !full_text.is_empty() && !is_metadata_or_credit_line(&full_text) {
            lines.push(LrcLine {
                time: p_start,
                text: full_text,
                translation: None,
                romaji: None,
                words: if !words.is_empty() { Some(words) } else { None },
            });
        }
    }

    lines.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    lines
}

pub fn align_secondary_lyrics(lines: &mut Vec<LrcLine>, trans_lrc: Option<&str>, romaji_lrc: Option<&str>) {
    if lines.is_empty() || (trans_lrc.is_none() && romaji_lrc.is_none()) {
        return;
    }

    let parse_simple = |text: &str| -> Vec<(f64, String)> {
        let mut res = Vec::new();
        let Ok(re) = regex::Regex::new(r"\[(\d+):(\d+)(?:\.(\d+))?\](.*)") else { return res; };
        for line in text.lines() {
            let line = line.trim();
            if let Some(cap) = re.captures(line) {
                let m: f64 = cap[1].parse().unwrap_or(0.0);
                let s: f64 = cap[2].parse().unwrap_or(0.0);
                let ms: f64 = cap.get(3).map_or(0.0, |v| {
                    let mut st = v.as_str().to_string();
                    while st.len() < 3 { st.push('0'); }
                    st[..3].parse().unwrap_or(0.0)
                });
                let t = m * 60.0 + s + ms / 1000.0;
                let txt = cap[4].trim().to_string();
                if !txt.is_empty() && !is_metadata_or_credit_line(&txt) {
                    res.push((t, txt));
                }
            }
        }
        res.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        res
    };

    let trans_list = trans_lrc.map(parse_simple).unwrap_or_default();
    let romaji_list = romaji_lrc.map(parse_simple).unwrap_or_default();

    // ── 智能对齐翻译（自适应时间轴漂移补偿，杜绝半途丢翻译与间奏污染） ──
    if !trans_list.is_empty() {
        let mut running_offset = 0.0_f64;
        let mut last_match_idx: Option<usize> = None;

        for line in lines.iter_mut() {
            // 铁律：若 KRC 原生已自带 100% 精准翻译，绝对不被第三方覆盖！
            if line.translation.is_some() {
                continue;
            }

            let adjusted_target_time = line.time + running_offset;
            let mut best_idx = None;
            let mut min_diff = 1.0_f64;

            let start_search = last_match_idx.map(|idx| idx + 1).unwrap_or(0);
            for (idx, (t, _)) in trans_list.iter().enumerate().skip(start_search) {
                let diff = (t - adjusted_target_time).abs();
                if diff < min_diff {
                    min_diff = diff;
                    best_idx = Some(idx);
                } else if *t > adjusted_target_time + 1.5 {
                    // 已超出候选时间窗口，停止向后搜索
                    break;
                }
            }

            if let Some(idx) = best_idx {
                let (t, ref txt) = trans_list[idx];
                line.translation = Some(txt.clone());
                let current_drift = t - line.time;
                let clamped_drift = current_drift.clamp(-1.0, 1.0);
                running_offset = running_offset * 0.7 + clamped_drift * 0.3;
                last_match_idx = Some(idx);
            }
        }
    }

    // ── 智能对齐罗马音（自适应时间轴漂移补偿） ──
    if !romaji_list.is_empty() {
        let mut running_offset = 0.0_f64;
        let mut last_match_idx: Option<usize> = None;

        for line in lines.iter_mut() {
            // 铁律：若 KRC 原生已自带罗马音，绝对不被覆盖！
            if line.romaji.is_some() {
                continue;
            }

            let adjusted_target_time = line.time + running_offset;
            let mut best_idx = None;
            let mut min_diff = 1.0_f64;

            let start_search = last_match_idx.map(|idx| idx + 1).unwrap_or(0);
            for (idx, (t, _)) in romaji_list.iter().enumerate().skip(start_search) {
                let diff = (t - adjusted_target_time).abs();
                if diff < min_diff {
                    min_diff = diff;
                    best_idx = Some(idx);
                } else if *t > adjusted_target_time + 1.5 {
                    break;
                }
            }

            if let Some(idx) = best_idx {
                let (t, ref txt) = romaji_list[idx];
                line.romaji = Some(txt.clone());
                let current_drift = t - line.time;
                let clamped_drift = current_drift.clamp(-1.0, 1.0);
                running_offset = running_offset * 0.7 + clamped_drift * 0.3;
                last_match_idx = Some(idx);
            }
        }
    }
}

fn url_encode(input: &str) -> String {
    let mut encoded = String::new();
    for b in input.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            _ => {
                encoded.push_str(&format!("%{:02X}", b));
            }
        }
    }
    encoded
}

fn parse_time_text(text: &str) -> f64 {
    if let Some(first_part) = text.split('/').next() {
        let parts: Vec<&str> = first_part.trim().split(':').collect();
        if parts.len() == 2 {
            let m: f64 = parts[0].parse().unwrap_or(0.0);
            let s: f64 = parts[1].parse().unwrap_or(0.0);
            return m * 60.0 + s;
        } else if parts.len() == 3 {
            let h: f64 = parts[0].parse().unwrap_or(0.0);
            let m: f64 = parts[1].parse().unwrap_or(0.0);
            let s: f64 = parts[2].parse().unwrap_or(0.0);
            return h * 3600.0 + m * 60.0 + s;
        }
    }
    0.0
}

fn parse_duration_text(text: &str) -> Option<f64> {
    if let Some(second_part) = text.split('/').nth(1) {
        let parts: Vec<&str> = second_part.trim().split(':').collect();
        if parts.len() == 2 {
            let m: f64 = parts[0].parse().unwrap_or(0.0);
            let s: f64 = parts[1].parse().unwrap_or(0.0);
            let total = m * 60.0 + s;
            if total > 0.0 {
                return Some(total);
            }
        } else if parts.len() == 3 {
            let h: f64 = parts[0].parse().unwrap_or(0.0);
            let m: f64 = parts[1].parse().unwrap_or(0.0);
            let s: f64 = parts[2].parse().unwrap_or(0.0);
            let total = h * 3600.0 + m * 60.0 + s;
            if total > 0.0 {
                return Some(total);
            }
        }
    }
    None
}

fn strip_artist_feat(artist: &str) -> String {
    if let Ok(re) = regex::Regex::new(r"(?i)\s*(?:feat\.?|ft\.?|×|&|with)\s+.*$") {
        re.replace(artist, "").trim().to_string()
    } else {
        artist.to_string()
    }
}

pub fn start_cdp_poller(
    app_handle: AppHandle,
    mut lyric_cmd_rx: tokio::sync::mpsc::UnboundedReceiver<LyricCommand>,
) {
    tauri::async_runtime::spawn(async move {
        let client = reqwest::Client::new();
        loop {
            // Determine ports according to runtime_mode
            let current_mode = {
                let state = app_handle.state::<crate::AppState>();
                state.runtime_mode.read().map(|m| m.clone()).unwrap_or_else(|_| "dynamic".to_string())
            };

            // In Chrome mode, or Dynamic mode when Chrome is running, SMTC handles Chrome.
            // CDP poller must NOT poll port 9222 or emit disconnected events!
            if current_mode == "chrome" || (current_mode == "dynamic" && crate::is_chrome_process_running()) {
                tokio::time::sleep(Duration::from_millis(1000)).await;
                continue;
            }

            // Standalone internal window uses port 9223
            let ports: Vec<u16> = vec![9223];

            let mut matched_target = None;
            let mut port_open = false;

            for port in ports {
                let list_url = format!("http://127.0.0.1:{}/json", port);
                if let Ok(resp) = client.get(&list_url).timeout(Duration::from_millis(800)).send().await {
                    port_open = true;
                    if let Ok(targets) = resp.json::<Vec<ChromeTarget>>().await {
                        let ytm_target = targets.into_iter().find(|t| {
                            let is_page = t.target_type.as_deref().map(|ty| ty == "page").unwrap_or(true);
                            let is_ytm = t.url
                                .as_ref()
                                .map(|u| u.contains("music.youtube.com") && !u.ends_with(".js"))
                                .unwrap_or(false);
                            is_page && is_ytm
                        });

                        if let Some(target) = ytm_target {
                            matched_target = Some((port, target));
                            break;
                        }
                    }
                }
            }

            if let Some((port, target)) = matched_target {
                if let Some(ws_url) = target.web_socket_debugger_url {
                    let source_desc = if port == 9222 { "External Chrome" } else { "Standalone Window" };
                    let _ = app_handle.emit(
                        "chrome-status",
                        serde_json::json!({
                            "status": "connected",
                            "message": format!("Connected to YouTube Music ({}) via CDP", source_desc)
                        }),
                    );

                    if let Err(e) = run_cdp_session(app_handle.clone(), &ws_url, port, &mut lyric_cmd_rx).await {
                        eprintln!("[CDP] Session error: {}", e);
                    }
                }
            } else if port_open {
                let _ = app_handle.emit(
                    "chrome-status",
                    serde_json::json!({
                        "status": "waiting",
                        "message": "Player connected, waiting for music.youtube.com tab..."
                    }),
                );
                tokio::time::sleep(Duration::from_millis(1500)).await;
            } else {
                let _ = app_handle.emit(
                    "chrome-status",
                    serde_json::json!({
                        "status": "disconnected",
                        "message": "Waiting for YouTube Music player..."
                    }),
                );
                tokio::time::sleep(Duration::from_millis(1500)).await;
            }

            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

/// Strip parenthesized content from track name.
#[allow(dead_code)]
fn strip_track_parens(track: &str) -> String {
    if let Ok(re) = regex::Regex::new(r"\s*[\(\[\{].*?[\)\]\}]\s*") {
        re.replace_all(track, "").trim().to_string()
    } else {
        track.to_string()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct GeminiSongInfo {
    pub track: Option<String>,
    #[serde(rename = "track_romanized")]
    pub track_romanized: Option<String>,
    #[serde(rename = "track_english")]
    pub track_english: Option<String>,
    pub artist: Option<String>,
    #[serde(rename = "artist_alt")]
    pub artist_alt: Option<String>,
}

pub fn normalize_roman_numerals(s: &str) -> String {
    s.replace('Ⅰ', "I")
        .replace('Ⅱ', "II")
        .replace('Ⅲ', "III")
        .replace('Ⅳ', "IV")
        .replace('Ⅴ', "V")
        .replace('Ⅵ', "VI")
        .replace('Ⅶ', "VII")
        .replace('Ⅷ', "VIII")
        .replace('Ⅸ', "IX")
        .replace('Ⅹ', "X")
}

pub fn normalize_roman_to_arabic(s: &str) -> String {
    let re = regex::Regex::new(r"(?i)\bIV\b").unwrap();
    let res = re.replace_all(s, "4").to_string();
    let re = regex::Regex::new(r"(?i)\bIII\b").unwrap();
    let res = re.replace_all(&res, "3").to_string();
    let re = regex::Regex::new(r"(?i)\bII\b").unwrap();
    let res = re.replace_all(&res, "2").to_string();
    let re = regex::Regex::new(r"(?i)\bI\b").unwrap();
    re.replace_all(&res, "1").to_string()
}

pub fn is_agency_or_label_channel(artist: &str) -> bool {
    let lower = artist.to_lowercase();
    let agencies = [
        "smtown", "hybe labels", "jyp entertainment", "1thek", "starshiptv",
        "stone music", "mnet", "yg entertainment", "woollim", "cube", "fnc",
        "p nation", "toho animation", "sony music", "avex", "king records",
        "ponycanyon", "flyingdog", "lantis", "vevo", "official channel",
        "records", "entertainment", "チャンネル", "channel", "ch.",
        "プロジェクトセカイ", "プロセカ", "project sekai", "カラフルステージ",
        "bandori", "バンドリ", "bang dream", "genshin", "hoyoverse",
        "hololive", "nijisanji", "ホロライブ", "にじさんじ",
        "official audio", "official video", "official topic", "- topic",
        "公式", "公式チャンネル"
    ];
    for agency in &agencies {
        if lower.contains(agency) {
            return true;
        }
    }
    false
}

pub fn smart_extract_song_metadata(title: &str, artist: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut add_pair = |a: &str, t: &str| {
        let a_clean = a.trim();
        let t_clean = clean_track_name(t);
        if !t_clean.is_empty() {
            let key = (a_clean.to_string(), t_clean.clone());
            if !pairs.contains(&key) {
                pairs.push(key);
            }
            let norm_t = normalize_roman_numerals(&t_clean);
            if norm_t != t_clean {
                let norm_key = (a_clean.to_string(), norm_t.clone());
                if !pairs.contains(&norm_key) {
                    pairs.push(norm_key);
                }
            }
            let arabic_t = normalize_roman_to_arabic(&norm_t);
            if arabic_t != norm_t && arabic_t != t_clean {
                let arabic_key = (a_clean.to_string(), arabic_t);
                if !pairs.contains(&arabic_key) {
                    pairs.push(arabic_key);
                }
            }
        }
    };

    let is_agency = is_agency_or_label_channel(artist);

    // 1. Japanese quote pattern: e.g. YOASOBI「アイドル」, Eve「廻廻奇譚」, Aimer『残響散歌』
    if let Ok(re) = regex::Regex::new(r"^(.*?)[「『]([^」』]+)[」』]") {
        if let Some(caps) = re.captures(title) {
            let before = caps.get(1).map(|m| m.as_str()).unwrap_or("").trim();
            let track = caps.get(2).map(|m| m.as_str()).unwrap_or("").trim();
            let clean_t = clean_track_name(track);
            let clean_b = clean_track_name(before);
            if !clean_t.is_empty() {
                if !clean_b.is_empty() {
                    add_pair(&clean_b, &clean_t);
                }
                add_pair("", &clean_t);
            }
        }
    }

    // 2. Korean / English quotes pattern: e.g. aespa 에스파 'Supernova' MV, NewJeans 'How Sweet'
    if let Ok(re) = regex::Regex::new(r#"^(.*?)[‘'“"]([^‘'”"]+)[’'”"]"#) {
        if let Some(caps) = re.captures(title) {
            let before = caps.get(1).map(|m| m.as_str()).unwrap_or("").trim();
            let track = caps.get(2).map(|m| m.as_str()).unwrap_or("").trim();
            let clean_t = clean_track_name(track);
            let clean_b = clean_track_name(before);
            if !clean_t.is_empty() {
                if !clean_b.is_empty() {
                    add_pair(&clean_b, &clean_t);
                }
                add_pair("", &clean_t);
            }
        }
    }

    // 3. Korean 1theK underscore pattern: "[MV] Artist _ Title"
    if title.contains(" _ ") {
        let parts: Vec<&str> = title.split(" _ ").collect();
        if parts.len() >= 2 {
            add_pair(parts[0], parts[1]);
            add_pair("", parts[1]);
        }
    }

    // 4. Slash pattern: "Track / Composer - Covered by Singer" or "Track / Artist" or "Artist / Track"
    if title.contains('/') || title.contains('／') {
        let parts: Vec<&str> = title.split(|c| c == '/' || c == '／').collect();
        if parts.len() >= 2 {
            let p0 = parts[0].trim();
            let mut p1 = parts[1].trim().to_string();
            if let Ok(re) = regex::Regex::new(r"(?i)\s*[-\u{2013}\u{2014}]?\s*(?:Covered|Cover|Sang|Sung)\s+by\b.+$") {
                p1 = re.replace(&p1, "").trim().to_string();
            }
            if let Ok(re) = regex::Regex::new(r"(?i)\s*\(\s*Cover(?:ed)?(?:\s+by\s+.+?)?\s*\)") {
                p1 = re.replace(&p1, "").trim().to_string();
            }
            let p1_clean_artist = strip_artist_feat(&p1);
            let p0_clean_artist = strip_artist_feat(p0);

            // Pattern A: Track / Artist (e.g. アンチユー / MORE MORE JUMP! × 巡音ルカ)
            if !p0.is_empty() {
                if !p1_clean_artist.is_empty() {
                    add_pair(&p1_clean_artist, p0);
                }
                if !p1.is_empty() {
                    add_pair(&p1, p0);
                }
                add_pair("", p0);
            }

            // Pattern B: Artist / Track (e.g. MORE MORE JUMP! / アンチユー)
            if !p1.is_empty() {
                if !p0_clean_artist.is_empty() {
                    add_pair(&p0_clean_artist, &p1);
                }
                if !p0.is_empty() {
                    add_pair(p0, &p1);
                }
                add_pair("", &p1);
            }
        }
    }

    // 5. Hyphen pattern: "Artist - Track" or "Track - Artist"
    if title.contains(" - ") || title.contains(" – ") {
        let parts: Vec<&str> = title.split(|c| c == '-' || c == '–' || c == '—').collect();
        if parts.len() >= 2 {
            let p0 = parts[0].trim();
            let mut p1 = parts[1].trim().to_string();
            if let Ok(re) = regex::Regex::new(r"(?i)\s*(?:Covered|Cover|Sang|Sung)\s+by\b.+$") {
                p1 = re.replace(&p1, "").trim().to_string();
            }
            add_pair(p0, &p1);
            add_pair(&p1, p0);
            add_pair("", &p1);
            add_pair("", p0);
        }
    }

    // 6. Raw cleaned track + original artist (ignore artist if it's an agency channel)
    let cleaned = clean_track_name(title);
    if !is_agency {
        add_pair(artist, &cleaned);
        add_pair(artist, title);
    }
    add_pair("", &cleaned);

    pairs
}

pub async fn call_gemini_song_analysis(
    client: &reqwest::Client,
    api_key: &str,
    title: &str,
    artist: &str,
    duration_sec: Option<f64>,
) -> Result<GeminiSongInfo, String> {
    if api_key.trim().is_empty() {
        return Err("未配置 Gemini API Key".to_string());
    }

    let dur_str = duration_sec.map(|d| format!("{:.0} seconds", d)).unwrap_or_else(|| "unknown".to_string());
    let prompt = format!(
        r#"You are an expert music metadata analyzer specializing in Japanese, Chinese, and English songs.
Given this YouTube video title and channel name, identify the ORIGINAL song and its ORIGINAL artist/composer.

CRITICAL RULES:
1. If this is a COVER (歌ってみた, Covered by, カバー, etc.), output the ORIGINAL artist/composer, NOT the cover singer.
2. For Vocaloid songs, the artist should be the PRODUCER (e.g. "Orangestar", "DECO*27", "蝶々P"), not the Vocaloid character.
3. Clean the track name: remove tags like MV, Cover, piano ver, feat, Official Video, PV, Reloaded, etc.
4. Provide the track name in its ORIGINAL language (Japanese/Chinese/English as appropriate).
5. Also provide a romanized version of the track if the original is in Japanese/Chinese.
6. Also provide an English translation of the track name if you know one.
7. Provide alternative artist names if any exist (e.g. both Japanese and romanized names).

Return ONLY a valid JSON object with these keys:
- "track": the cleaned original track name
- "track_romanized": romanized version (or same as track if already in latin script)
- "track_english": English translation (or empty string if unknown)
- "artist": original artist/composer name
- "artist_alt": alternative artist name (e.g. romanized, or empty string)

Title: "{}"
Channel/Artist: "{}"
Duration: {}"#,
        title, artist, dur_str
    );

    let body = serde_json::json!({
        "contents": [{
            "parts": [{ "text": prompt }]
        }],
        "generationConfig": {
            "responseMimeType": "application/json"
        }
    });

    let models = [
        "gemini-3.5-flash-lite",            // 用户指定首选
        "gemini-3.1-flash-lite",            // 用户指定次选
        "gemini-2.5-flash",                 // 均衡兜底
    ];
    let mut last_error = String::new();

    for model in &models {
        println!("[Gemini AI] Querying model: {}", model);
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            model, api_key.trim()
        );

        match client.post(&url)
            .header("Content-Type", "application/json")
            .header("User-Agent", "YouTubeMusicLyricsOverlay/1.0")
            .json(&body)
            .timeout(Duration::from_millis(3500))
            .send()
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.as_u16() == 402 {
                    return Err("Gemini API (402): 您的账号预付费额度已耗尽 (Prepayment credits depleted)，请在 Google AI Studio 充值或更换 API Key".to_string());
                }
                if status.as_u16() == 429 {
                    return Err("Gemini API (429): 已达到免费速率限制，请稍后再试".to_string());
                }
                if status.as_u16() == 400 {
                    return Err("Gemini API (400): API Key 无效或请求参数错误".to_string());
                }
                if status.as_u16() == 404 {
                    last_error = format!("Model {} not found (404)", model);
                    continue;
                }
                if !status.is_success() {
                    last_error = format!("HTTP error: {}", status);
                    continue;
                }

                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(text) = json["candidates"][0]["content"]["parts"][0]["text"].as_str() {
                        let clean_text = text.trim();
                        let json_str = if clean_text.starts_with("```") {
                            let lines: Vec<&str> = clean_text.lines().collect();
                            if lines.len() >= 3 {
                                lines[1..lines.len() - 1].join("\n")
                            } else {
                                clean_text.to_string()
                            }
                        } else {
                            clean_text.to_string()
                        };

                        if let Ok(info) = serde_json::from_str::<GeminiSongInfo>(&json_str) {
                            return Ok(info);
                        }
                    }
                }
            }
            Err(e) => {
                last_error = format!("Network error: {}", e);
            }
        }
    }

    Err(if last_error.is_empty() { "Gemini API 请求失败".to_string() } else { last_error })
}

pub async fn call_nvidia_song_analysis(
    client: &reqwest::Client,
    api_key: &str,
    title: &str,
    artist: &str,
    duration_sec: Option<f64>,
) -> Result<GeminiSongInfo, String> {
    if api_key.trim().is_empty() {
        return Err("未配置 NVIDIA API Key".to_string());
    }

    let dur_str = duration_sec.map(|d| format!("{:.0} seconds", d)).unwrap_or_else(|| "unknown".to_string());
    let prompt = format!(
        r#"You are an expert music metadata analyzer specializing in Japanese, Chinese, and English songs.
Given this YouTube video title and channel name, identify the ORIGINAL song and its ORIGINAL artist/composer.

CRITICAL RULES:
1. If this is a COVER (歌ってみた, Covered by, カバー, etc.), output the ORIGINAL artist/composer, NOT the cover singer.
2. For Vocaloid songs, the artist should be the PRODUCER (e.g. "Orangestar", "DECO*27", "蝶々P"), not the Vocaloid character.
3. Clean the track name: remove tags like MV, Cover, piano ver, feat, Official Video, PV, Reloaded, etc.
4. Provide the track name in its ORIGINAL language (Japanese/Chinese/English as appropriate).
5. Also provide a romanized version of the track if the original is in Japanese/Chinese.
6. Also provide an English translation of the track name if you know one.
7. Provide alternative artist names if any exist (e.g. both Japanese and romanized names).

Return ONLY a valid JSON object with these keys:
- "track": the cleaned original track name
- "track_romanized": romanized version (or same as track if already in latin script)
- "track_english": English translation (or empty string if unknown)
- "artist": original artist/composer name
- "artist_alt": alternative artist name (e.g. romanized, or empty string)

Title: "{}"
Channel/Artist: "{}"
Duration: {}"#,
        title, artist, dur_str
    );

    let models = [
        "meta/llama-3.2-11b-vision-instruct",
        "deepseek-ai/deepseek-v4.1-flash",
        "z-ai/glm-5.3-flash",
    ];

    let url = "https://integrate.api.nvidia.com/v1/chat/completions";
    let mut last_error = String::new();

    for model in &models {
        println!("[NVIDIA AI] Querying model: {}", model);
        let body = serde_json::json!({
            "model": model,
            "messages": [
                {
                    "role": "user",
                    "content": prompt
                }
            ],
            "temperature": 0.1,
            "max_tokens": 1536
        });

        match client.post(url)
            .header("Authorization", format!("Bearer {}", api_key.trim()))
            .header("Content-Type", "application/json")
            .header("User-Agent", "YouTubeMusicLyricsOverlay/1.0")
            .json(&body)
            .timeout(Duration::from_millis(3000))
            .send()
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.as_u16() == 401 || status.as_u16() == 403 {
                    return Err("NVIDIA API (401/403): API Key 无效或未授权，请检查在 build.nvidia.com 领取的 nvapi-... Key".to_string());
                }
                if status.as_u16() == 402 {
                    return Err("NVIDIA API (402): 免费积分已耗尽 (Credits depleted)".to_string());
                }
                if status.as_u16() == 429 {
                    last_error = format!("NVIDIA API ({}) 达到速率限制，尝试备选模型", model);
                    continue;
                }
                if !status.is_success() {
                    last_error = format!("NVIDIA HTTP error: {}", status);
                    continue;
                }

                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(text) = json["choices"][0]["message"]["content"].as_str() {
                        let clean_text = text.trim();
                        let json_str = if clean_text.starts_with("```") {
                            let lines: Vec<&str> = clean_text.lines().collect();
                            if lines.len() >= 3 {
                                lines[1..lines.len() - 1].join("\n")
                            } else {
                                clean_text.to_string()
                            }
                        } else {
                            clean_text.to_string()
                        };

                        if let Ok(info) = serde_json::from_str::<GeminiSongInfo>(&json_str) {
                            return Ok(info);
                        } else if let (Some(start), Some(end)) = (clean_text.find('{'), clean_text.rfind('}')) {
                            if start < end {
                                if let Ok(info) = serde_json::from_str::<GeminiSongInfo>(&clean_text[start..=end]) {
                                    return Ok(info);
                                }
                            }
                        }
                    }
                }
            }
            Err(e) => {
                last_error = format!("NVIDIA network error: {}", e);
            }
        }
    }

    Err(if last_error.is_empty() { "NVIDIA API 请求失败".to_string() } else { last_error })
}

pub async fn fetch_hybrid_lyrics(
    app_handle: AppHandle,
    search_id: u64,
    current_isrc: Arc<Mutex<Option<String>>>,
    title: String,
    artist: String,
    current_duration: Arc<Mutex<Option<f64>>>,
    lrc_store: Arc<Mutex<Vec<LrcLine>>>,
    is_fetching: Arc<AtomicBool>,
    skipped_netease: Arc<Mutex<Vec<i64>>>,
    current_netease_id: Arc<Mutex<Option<i64>>>,
    skipped_lrclib: Arc<Mutex<Vec<i64>>>,
    current_lrclib_id: Arc<Mutex<Option<i64>>>,
    skipped_kugou: Arc<Mutex<Vec<String>>>,
    current_kugou_hash: Arc<Mutex<Option<String>>>,
    skip_isrc: Arc<AtomicBool>,
    skip_better_lyrics: Arc<AtomicBool>,
    current_active_source: Arc<Mutex<Option<String>>>,
    force_ai: bool,
) {
    is_fetching.store(true, Ordering::SeqCst);
    let _ = app_handle.emit("lrclib-status", serde_json::json!({ "status": "fetching" }));

    tauri::async_runtime::spawn(async move {
        let client = reqwest::Client::new();
        let skipped = skipped_netease.lock().await.clone();

        let mut official_title = String::new();
        let mut official_artist = String::new();

        // 1. Initial grace delay: if duration is not yet resolved (player still buffering audio track),
        // wait up to 350ms to allow YouTube Music audio element to fire loadedmetadata
        let mut initial_dur = *current_duration.lock().await;
        if initial_dur.is_none() {
            tokio::time::sleep(Duration::from_millis(350)).await;
            initial_dur = *current_duration.lock().await;
        }

        let initial_isrc = current_isrc.lock().await.clone();

        // ══════════════════════════════════════════════════════════════════════════
        // REGIONAL ROUTING & MULTI-ENGINE AI METADATA RESOLUTION (NVIDIA + GEMINI)
        // ══════════════════════════════════════════════════════════════════════════
        let music_lang = crate::lang::detect_music_language(initial_isrc.as_deref(), &artist, &title);
        println!("[Hybrid Pipeline] 🌐 Detected track language: {:?} (initial duration: {:?}, isrc: {:?})", music_lang, initial_dur, initial_isrc);

        let (gemini_key, nvidia_key, ai_priority) = {
            let state = app_handle.state::<crate::AppState>();
            (
                state.gemini_api_key.read().map(|k| k.clone()).unwrap_or_default(),
                state.nvidia_api_key.read().map(|k| k.clone()).unwrap_or_default(),
                state.ai_priority.read().map(|k| k.clone()).unwrap_or_else(|_| "nvidia".to_string()),
            )
        };

        let has_ai_key = !gemini_key.is_empty() || !nvidia_key.is_empty();
        let is_channel = is_agency_or_label_channel(&artist);
        let has_complex_title = title.contains('/') || title.contains('／') || title.contains('『') || title.contains('「') || title.contains('【') || is_channel;

        if has_ai_key && (force_ai || music_lang == crate::lang::MusicLanguage::Japanese || music_lang == crate::lang::MusicLanguage::Korean || has_complex_title) {
            let mut resolved_ai: Option<GeminiSongInfo> = None;
            
            let use_gemini_first = match ai_priority.as_str() {
                "nvidia" => false,
                "gemini" => true,
                _ => !gemini_key.is_empty(), // "auto": prefer gemini if set, else nvidia
            };

            if use_gemini_first {
                if !gemini_key.is_empty() {
                    println!("[Hybrid Pipeline] 🤖 Invoking Gemini AI for metadata resolution...");
                    let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                        "status": "progress",
                        "message": "🤖 正在通过 Gemini AI 智能解析真实歌名与原曲歌手..."
                    }));
                    match call_gemini_song_analysis(&client, &gemini_key, &title, &artist, initial_dur).await {
                        Ok(ai) => {
                            println!("[Gemini AI] ✅ Succeeded!");
                            resolved_ai = Some(ai);
                        }
                        Err(err) => {
                            eprintln!("[Gemini AI] ⚠️ Failed: {}. Trying NVIDIA fallback if available...", err);
                        }
                    }
                }
                if resolved_ai.is_none() && !nvidia_key.is_empty() {
                    println!("[Hybrid Pipeline] 🤖 Fallback: Invoking NVIDIA AI for metadata resolution...");
                    let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                        "status": "progress",
                        "message": "🤖 正在通过 NVIDIA AI (备用) 智能解析真实歌名与原曲歌手..."
                    }));
                    if let Ok(ai) = call_nvidia_song_analysis(&client, &nvidia_key, &title, &artist, initial_dur).await {
                        resolved_ai = Some(ai);
                    }
                }
            } else {
                if !nvidia_key.is_empty() {
                    println!("[Hybrid Pipeline] 🤖 Invoking NVIDIA AI for metadata resolution...");
                    let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                        "status": "progress",
                        "message": "🤖 正在通过 NVIDIA AI 智能解析真实歌名与原曲歌手..."
                    }));
                    match call_nvidia_song_analysis(&client, &nvidia_key, &title, &artist, initial_dur).await {
                        Ok(ai) => {
                            println!("[NVIDIA AI] ✅ Succeeded!");
                            resolved_ai = Some(ai);
                        }
                        Err(err) => {
                            eprintln!("[NVIDIA AI] ⚠️ Failed: {}. Trying Gemini fallback if available...", err);
                        }
                    }
                }
                if resolved_ai.is_none() && !gemini_key.is_empty() {
                    println!("[Hybrid Pipeline] 🤖 Fallback: Invoking Gemini AI for metadata resolution...");
                    let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                        "status": "progress",
                        "message": "🤖 正在通过 Gemini AI (备用) 智能解析真实歌名与原曲歌手..."
                    }));
                    if let Ok(ai) = call_gemini_song_analysis(&client, &gemini_key, &title, &artist, initial_dur).await {
                        resolved_ai = Some(ai);
                    }
                }
            }

            if let Some(ai) = resolved_ai {
                let ai_track = ai.track.unwrap_or_default();
                let ai_artist = ai.artist.unwrap_or_default();
                if !ai_track.is_empty() {
                    println!("[AI Resolver] ✅ Resolved canonical metadata: \"{}\" by \"{}\"", ai_track, ai_artist);
                    official_title = ai_track;
                    official_artist = ai_artist;
                }
            }
        }

        let clean_target = clean_track_name(&title);
        let clean_pairs = smart_extract_song_metadata(&title, &artist);

        let mut expected_titles_vec: Vec<String> = Vec::new();
        if !clean_target.is_empty() {
            expected_titles_vec.push(clean_target.clone());
        }
        if !official_title.is_empty() && !expected_titles_vec.contains(&official_title) {
            expected_titles_vec.push(official_title.clone());
        }
        let expected_title_refs: Vec<&str> = expected_titles_vec.iter().map(|s| s.as_str()).collect();

        let target_track = if !clean_target.is_empty() {
            clean_target.clone()
        } else if !official_title.is_empty() {
            official_title.clone()
        } else {
            title.clone()
        };

        // ── 构建酷狗候选词 (优先原生干净名称与歌手，确保零误判；AI解析的原作者/原曲名作为强化备选) ──
        let mut kg_candidates: Vec<String> = Vec::new();
        for (a, t) in &clean_pairs {
            if !a.is_empty() {
                let cand = format!("{} {}", a, t);
                if !kg_candidates.contains(&cand) {
                    kg_candidates.push(cand);
                }
            }
            if !kg_candidates.contains(t) {
                kg_candidates.push(t.clone());
            }
        }
        if !official_title.is_empty() {
            if !official_artist.is_empty() {
                let ai_cand = format!("{} {}", official_artist, official_title);
                if !kg_candidates.contains(&ai_cand) {
                    kg_candidates.push(ai_cand);
                }
            }
            if !kg_candidates.contains(&official_title) {
                kg_candidates.push(official_title.clone());
            }
        }

        // ── 构建网易云与备用候选词 ──
        let mut search_pairs: Vec<(String, String)> = Vec::new();
        let mut add_pair = |a: &str, t: &str| {
            let key = (a.trim().to_string(), t.trim().to_string());
            if !key.1.is_empty() && !search_pairs.contains(&key) {
                search_pairs.push(key);
            }
        };

        for (a, t) in &clean_pairs {
            add_pair(a, t);
        }
        if !official_title.is_empty() {
            add_pair(&official_artist, &official_title);
            add_pair("", &official_title);
        }

        let mut seen = std::collections::HashSet::new();
        let mut net_variants: Vec<String> = Vec::new();
        for (a, t) in &search_pairs {
            if !a.is_empty() {
                let kw = format!("{} {}", a, t);
                if seen.insert(kw.to_lowercase()) {
                    net_variants.push(kw);
                }
            }
            if seen.insert(t.to_lowercase()) {
                net_variants.push(t.clone());
            }
        }

        // ══════════════════════════════════════════════════════════════════════════
        // 🔄 PROGRESSIVE RETRY LOOP (最多重试 10 次，长达 1.5 分钟边播边搜逐字打轴)
        // 规则：
        // 1. Tier 1 (ISRC 逐字) == 酷狗音乐 KRC (逐字) > Tier 2 (网易云 行级) > Tier 3 (LRCLIB)
        // 2. 任何一次尝试只要找到 Tier 1 或 酷狗 KRC 逐字，立即平滑升级上屏并彻底终止！
        // 3. 若 Tier 2 网易云先找到，立即上屏让用户有词看，后台继续重试 Tier 1 与 酷狗 KRC
        // 4. 若在唱过程中歌曲时长/网络就绪，自动秒级抓取逐字歌词，无需用户手动按快捷键
        // ══════════════════════════════════════════════════════════════════════════
        let mut has_word_sync = false;
        let mut has_tier2_applied = false;
        let mut has_tier3_applied = false;

        let total_attempts = 10;
        for attempt in 1..=total_attempts {
            if SEARCH_ID_COUNTER.load(Ordering::SeqCst) != search_id {
                println!("[Hybrid Pipeline] ⚠️ Search #{} superseded at attempt #{}, exiting.", search_id, attempt);
                return;
            }

            // Dynamically query latest live duration and live ISRC from CDP loop
            let live_duration = *current_duration.lock().await;
            let live_isrc = current_isrc.lock().await.clone();

            println!("[Hybrid Pipeline] 🔄 [Attempt {}/{}] Searching for \"{}\" (live duration: {:?})...", attempt, total_attempts, target_track, live_duration);
            if !has_tier2_applied && !has_tier3_applied {
                let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                    "status": "progress",
                    "message": format!("正在检索逐字歌词 (第 {}/{} 次)...", attempt, total_attempts)
                }));
            }

            // ─────────────────────────────────────────────────────────────────
            // 1. TIER 1 (ISRC 逐字) & 酷狗 KRC (单字逐字) [并列最高级]
            // ─────────────────────────────────────────────────────────────────
            let mut word_sync_lines: Option<Vec<LrcLine>> = None;
            let mut word_sync_source = "";

            // 1.1 ISRC 专属逐字检索
            if !skip_isrc.load(Ordering::SeqCst) && word_sync_lines.is_none() {
                if let Some(ref code) = live_isrc {
                    let clean_code = code.trim().to_uppercase();
                    if clean_code.len() == 12 {
                        let json_url = format!("https://lrc.red/s/{}.json", clean_code);
                        if let Ok(resp) = client.get(&json_url).header("User-Agent", "YouTubeMusicLyricsOverlay/0.2").timeout(Duration::from_secs(3)).send().await {
                            if resp.status().is_success() {
                                if let Ok(meta) = resp.json::<serde_json::Value>().await {
                                    let sync_type = meta.get("sync").and_then(|v| v.as_str()).unwrap_or("");
                                    if sync_type == "word" {
                                        let ttml_url = format!("https://lrc.red/s/{}.ttml", clean_code);
                                        if let Ok(ttml_resp) = client.get(&ttml_url).header("User-Agent", "YouTubeMusicLyricsOverlay/0.2").timeout(Duration::from_secs(4)).send().await {
                                            if ttml_resp.status().is_success() {
                                                if let Ok(ttml_text) = ttml_resp.text().await {
                                                    let ttml_lines = parse_ttml_lyrics(&ttml_text);
                                                    if !ttml_lines.is_empty() {
                                                        println!("[Hybrid Pipeline] ✅ [Attempt {}/{}] Tier 1 Matched: ISRC Syllable Word Sync ({} lines)", attempt, total_attempts, ttml_lines.len());
                                                        word_sync_lines = Some(ttml_lines);
                                                        word_sync_source = "isrc_syllables";
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // 1.2 Better Lyrics (针对欧美歌曲官方 TTML 缓存)
            if !skip_better_lyrics.load(Ordering::SeqCst) && music_lang == crate::lang::MusicLanguage::EnglishWestern && word_sync_lines.is_none() {
                let bl_artist = if !official_artist.is_empty() { &official_artist } else { &artist };
                let bl_title = if !official_title.is_empty() { &official_title } else { &title };
                if let Some(ttml_text) = crate::better_lyrics::search_better_lyrics_ttml(&client, bl_artist, bl_title).await {
                    let parsed = parse_ttml_lyrics(&ttml_text);
                    if !parsed.is_empty() {
                        println!("[Hybrid Pipeline] ✅ [Attempt {}/{}] Better Lyrics Word Sync ({} lines)", attempt, total_attempts, parsed.len());
                        word_sync_lines = Some(parsed);
                        word_sync_source = "better_lyrics";
                    }
                }
            }

            // 1.3 酷狗音乐 KRC 逐字引擎（按尝试次数自动轮换关键词，使用最新 live_duration）
            if word_sync_lines.is_none() {
                let skipped_kg_list = skipped_kugou.lock().await.clone();
                let mut rotated_kg = kg_candidates.to_vec();
                let rot_offset = (attempt - 1) + skipped.len() + skipped_kg_list.len();
                if rot_offset > 0 && !rotated_kg.is_empty() {
                    let rot = rot_offset % rotated_kg.len();
                    rotated_kg.rotate_left(rot);
                }

                for cand in &rotated_kg {
                    let trimmed = cand.trim();
                    if trimmed.is_empty() { continue; }
                    if let Some((lines, hash)) = crate::kugou::search_kugou_krc(&client, trimmed, &expected_title_refs, live_duration, &skipped_kg_list).await {
                        if !lines.is_empty() {
                            println!("[Hybrid Pipeline] ✅ [Attempt {}/{}] Matched Kugou KRC Word Sync for \"{}\" (hash: {}, {} lines, dur: {:?})", attempt, total_attempts, trimmed, hash, lines.len(), live_duration);
                            *current_kugou_hash.lock().await = Some(hash);
                            word_sync_lines = Some(lines);
                            word_sync_source = "kugou_krc";
                            break;
                        }
                    }
                }
            }

            // 1.4 如果命中逐字打轴（Tier 1 或 酷狗 KRC 或 Better Lyrics）：
            if let Some(mut sync_lines) = word_sync_lines {
                let has_native_trans = sync_lines.iter().any(|l| l.translation.is_some());
                let has_native_romaji = sync_lines.iter().any(|l| l.romaji.is_some());

                // 若缺少翻译或罗马音，吸附网易云翻译/罗马音
                if !has_native_trans || !has_native_romaji {
                    let mut net_found = None;
                    for c in &net_variants {
                        let c_trimmed = c.trim();
                        if !c_trimmed.is_empty() {
                            if let Ok(Some(res)) = crate::netease::search_netease_by_keyword(&client, c_trimmed, &expected_title_refs, live_duration, &skipped).await {
                                if res.translation.is_some() || res.romaji.is_some() {
                                    net_found = Some(res);
                                    break;
                                } else if net_found.is_none() {
                                    net_found = Some(res);
                                }
                            }
                        }
                    }
                    if let Some(net_res) = net_found {
                        align_secondary_lyrics(
                            &mut sync_lines,
                            net_res.translation.as_deref(),
                            net_res.romaji.as_deref(),
                        );
                        *current_netease_id.lock().await = Some(net_res.id);
                    }
                }

                if SEARCH_ID_COUNTER.load(Ordering::SeqCst) != search_id {
                    println!("[Hybrid Pipeline] ⚠️ Search #{} superseded, ignoring word-sync match.", search_id);
                    return;
                }

                let count = sync_lines.len();
                *current_lrclib_id.lock().await = None;
                *current_active_source.lock().await = Some(word_sync_source.to_string());
                *lrc_store.lock().await = sync_lines;

                let _ = app_handle.emit("lrclib-status", serde_json::json!({
                    "status": "active",
                    "source": word_sync_source,
                    "lines": count
                }));
                let label = if word_sync_source == "better_lyrics" {
                    "Better Lyrics (逐字)"
                } else if word_sync_source == "isrc_syllables" {
                    "ISRC 逐字"
                } else {
                    "酷狗音乐 (KRC逐字)"
                };
                let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                    "status": "active",
                    "message": format!("{}: {}", label, if !official_title.is_empty() { &official_title } else { &title })
                }));

                if has_tier2_applied || has_tier3_applied {
                    println!("[Hybrid Pipeline] 🌟 [Attempt {}/{}] 边播边搜升级成功！已无缝切换至逐字渐变打轴歌词！", attempt, total_attempts);
                } else {
                    println!("[Hybrid Pipeline] 🏆 Tier 1 / 酷狗 KRC 逐字打轴成功命中！(Attempt {}/{}, source: {})。终止后续重试。", attempt, total_attempts, word_sync_source);
                }

                has_word_sync = true;
                if SEARCH_ID_COUNTER.load(Ordering::SeqCst) == search_id {
                    is_fetching.store(false, Ordering::SeqCst);
                }
                break; // 优先级最高，命中即退出！
            }

            // ─────────────────────────────────────────────────────────────────
            // 2. TIER 2: 网易云音乐 (若尚未上屏，先搜网易云展示给用户看，不让用户干等！)
            // ─────────────────────────────────────────────────────────────────
            if !has_tier2_applied && !has_word_sync {
                let mut net_attempts: Vec<String> = net_variants.to_vec();
                let rot_offset = (attempt - 1) + skipped.len();
                if rot_offset > 0 && !net_attempts.is_empty() {
                    let rot = rot_offset % net_attempts.len();
                    net_attempts.rotate_left(rot);
                }

                let mut net_found = None;
                for kw in net_attempts.iter().take(4) {
                    if let Ok(Some(net_res)) = crate::netease::search_netease_by_keyword(&client, kw, &expected_title_refs, live_duration, &skipped).await {
                        if net_res.translation.is_some() || net_res.romaji.is_some() {
                            net_found = Some(net_res);
                            break;
                        } else if net_found.is_none() && net_res.synced_lyrics.is_some() {
                            net_found = Some(net_res);
                        }
                    }
                }

                if let Some(net_res) = net_found {
                    if SEARCH_ID_COUNTER.load(Ordering::SeqCst) != search_id {
                        println!("[Hybrid Pipeline] ⚠️ Search #{} superseded, ignoring NetEase match.", search_id);
                        return;
                    }

                    let parsed = parse_lrc(
                        net_res.synced_lyrics.as_deref().unwrap_or(""),
                        net_res.translation.as_deref(),
                        net_res.romaji.as_deref(),
                    );
                    if !parsed.is_empty() {
                        let count = parsed.len();
                        println!("[Hybrid Pipeline] ⚡ Tier 2 (网易云) 先行命中并上屏！(Attempt {}/{}, {} lines)。后台继续尝试检索 Tier 1 / 酷狗 KRC 逐字...", attempt, total_attempts, count);
                        *current_netease_id.lock().await = Some(net_res.id);
                        *current_lrclib_id.lock().await = None;
                        *current_active_source.lock().await = Some("netease".to_string());
                        *lrc_store.lock().await = parsed;

                        let _ = app_handle.emit("lrclib-status", serde_json::json!({
                            "status": "active",
                            "source": "netease",
                            "lines": count
                        }));
                        let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                            "status": "progress",
                            "message": format!("网易云: {} (后台持续搜寻逐字渐变歌词...)", net_res.track_name)
                        }));
                        has_tier2_applied = true;
                    }
                }
            }

            // ─────────────────────────────────────────────────────────────────
            // 2.5 TIER 3: LRCLIB (若到第 5 次尝试前两级均未命中，先拉取 LRCLIB 兜底上屏，让用户有词看)
            // ─────────────────────────────────────────────────────────────────
            if attempt == 5 && !has_tier2_applied && !has_tier3_applied && !has_word_sync {
                println!("[Hybrid Pipeline] 🌐 第 5 次尝试前两级暂未就绪，先行调用 LRCLIB 全球库兜底上屏，后台继续持续搜寻逐字歌词...");
                let _ = app_handle.emit("lrclib-status", serde_json::json!({ "status": "fetching-lrclib" }));
                fetch_lrclib_lyrics_inner(
                    app_handle.clone(),
                    search_id,
                    search_pairs.clone(),
                    live_duration,
                    lrc_store.clone(),
                    skipped_lrclib.clone(),
                    current_lrclib_id.clone(),
                    current_netease_id.clone(),
                ).await;
                has_tier3_applied = true;
            }

            // ─────────────────────────────────────────────────────────────────
            // 3. 边播边搜渐进退避间隔（前期紧凑，后期按歌曲行进节奏持续搜寻）
            // ─────────────────────────────────────────────────────────────────
            if attempt < total_attempts {
                let sleep_ms = match attempt {
                    1 => 750,
                    2 => 1000,
                    3 => 1500,
                    4 => 2500,
                    5 => 4000,
                    6 => 6000,
                    7 => 8000,
                    8 => 10000,
                    9 => 12000,
                    _ => 15000,
                };
                tokio::time::sleep(Duration::from_millis(sleep_ms)).await;
            }
        }

        // ══════════════════════════════════════════════════════════════════════════
        // 重试结束后的最终裁决
        // ══════════════════════════════════════════════════════════════════════════
        if has_word_sync {
            return;
        }

        if has_tier2_applied {
            println!("[Hybrid Pipeline] ℹ️ 边播边搜循环结束，保持已上屏的网易云歌词。");
            let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                "status": "active",
                "message": format!("网易云精翻: {}", if !official_title.is_empty() { &official_title } else { &title })
            }));
            if SEARCH_ID_COUNTER.load(Ordering::SeqCst) == search_id {
                is_fetching.store(false, Ordering::SeqCst);
            }
            return;
        }

        if has_tier3_applied {
            println!("[Hybrid Pipeline] ℹ️ 边播边搜循环结束，保持已上屏的 LRCLIB 歌词。");
            if SEARCH_ID_COUNTER.load(Ordering::SeqCst) == search_id {
                is_fetching.store(false, Ordering::SeqCst);
            }
            return;
        }

        // ══════════════════════════════════════════════════════════════════════════
        // TIER 3: LRCLIB (若循环结束全部未曾命中，最终拉取全球备用库兜底)
        // ══════════════════════════════════════════════════════════════════════════
        println!("[Hybrid Pipeline] ⚠️ 尝试均未找到 Tier 1 / 酷狗 KRC / 网易云，退入 Tier 3 (LRCLIB 全球库)...");
        let _ = app_handle.emit("lrclib-status", serde_json::json!({ "status": "fetching-lrclib" }));
        let _ = app_handle.emit("ai-sync-status", serde_json::json!({
            "status": "progress",
            "message": "国内源未收录，正在通过 LRCLIB 全球备用库检索..."
        }));

        let final_dur = *current_duration.lock().await;
        fetch_lrclib_lyrics_inner(
            app_handle,
            search_id,
            search_pairs,
            final_dur,
            lrc_store,
            skipped_lrclib,
            current_lrclib_id,
            current_netease_id,
        ).await;

        if SEARCH_ID_COUNTER.load(Ordering::SeqCst) == search_id {
            is_fetching.store(false, Ordering::SeqCst);
        }
    });
}

async fn fetch_lrclib_lyrics(
    app_handle: AppHandle,
    search_id: u64,
    title: String,
    artist: String,
    duration: Option<f64>,
    lrc_store: Arc<Mutex<Vec<LrcLine>>>,
    is_fetching: Arc<AtomicBool>,
    skipped_lrclib: Arc<Mutex<Vec<i64>>>,
    current_lrclib_id: Arc<Mutex<Option<i64>>>,
    current_netease_id: Arc<Mutex<Option<i64>>>,
) {
    is_fetching.store(true, Ordering::SeqCst);
    let _ = app_handle.emit("lrclib-status", serde_json::json!({ "status": "fetching-lrclib" }));

    tauri::async_runtime::spawn(async move {
        let pairs = smart_extract_song_metadata(&title, &artist);
        fetch_lrclib_lyrics_inner(
            app_handle,
            search_id,
            pairs,
            duration,
            lrc_store,
            skipped_lrclib,
            current_lrclib_id,
            current_netease_id,
        ).await;
        if SEARCH_ID_COUNTER.load(Ordering::SeqCst) == search_id {
            is_fetching.store(false, Ordering::SeqCst);
        }
    });
}

async fn fetch_lrclib_lyrics_inner(
    app_handle: AppHandle,
    search_id: u64,
    search_pairs: Vec<(String, String)>,
    duration: Option<f64>,
    lrc_store: Arc<Mutex<Vec<LrcLine>>>,
    skipped_lrclib: Arc<Mutex<Vec<i64>>>,
    current_lrclib_id: Arc<Mutex<Option<i64>>>,
    current_netease_id: Arc<Mutex<Option<i64>>>,
) {
    let client = reqwest::Client::new();
    let skipped = skipped_lrclib.lock().await.clone();

    let pick_best = |results: &Vec<serde_json::Value>, max_duration_diff: f64| -> Option<serde_json::Value> {
        let has_duration = duration.map_or(false, |d| d > 0.0);
        let candidates: Vec<&serde_json::Value> = results.iter().filter(|item| {
            let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            if id == 0 || skipped.contains(&id) { return false; }
            if !has_duration || max_duration_diff == f64::INFINITY { return true; }
            let item_dur = item.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0);
            if item_dur == 0.0 { return true; }
            (item_dur - duration.unwrap()).abs() <= max_duration_diff
        }).collect();

        if candidates.is_empty() { return None; }

        let duration_diff = |item: &&serde_json::Value| -> f64 {
            if !has_duration { return 0.0; }
            let item_dur = item.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0);
            if item_dur == 0.0 { return 10.0; }
            (item_dur - duration.unwrap()).abs()
        };

        let mut best: Option<&serde_json::Value> = None;
        let mut min_diff = f64::INFINITY;
        for c in &candidates {
            if c.get("syncedLyrics").and_then(|s| s.as_str()).is_some() {
                let diff = duration_diff(c);
                if diff < min_diff { min_diff = diff; best = Some(c); }
            }
        }
        if let Some(b) = best { return Some(b.clone()); }

        None
    };

    let try_use_result = |data: &serde_json::Value| -> Option<(Vec<LrcLine>, i64, String)> {
        let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        if id == 0 { return None; }
        let track_name = data.get("trackName").and_then(|t| t.as_str()).unwrap_or("").to_string();
        if let Some(synced_lrc) = data.get("syncedLyrics").and_then(|s| s.as_str()) {
            let parsed = parse_lrc(synced_lrc, None, None);
            if !parsed.is_empty() {
                return Some((parsed, id, track_name));
            }
        }
        None
    };

    for (artist, track) in &search_pairs {
        // Step 1: Exact lookup if artist is present
        if !artist.is_empty() {
            let mut url = format!(
                "https://lrclib.net/api/get?artist_name={}&track_name={}",
                url_encode(artist),
                url_encode(track)
            );
            if let Some(dur) = duration {
                url.push_str(&format!("&duration={}", dur.round() as i64));
            }
            if let Ok(resp) = client.get(&url).header("User-Agent", "YouTubeMusicLyricsOverlay/0.1").send().await {
                if resp.status().is_success() {
                    if let Ok(data) = resp.json::<serde_json::Value>().await {
                        let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        if id != 0 && !skipped.contains(&id) {
                            if let Some((parsed, id, t_name)) = try_use_result(&data) {
                                if SEARCH_ID_COUNTER.load(Ordering::SeqCst) != search_id {
                                    println!("[LRCLIB] ⚠️ Search #{} superseded, ignoring match.", search_id);
                                    return;
                                }

                                let count = parsed.len();
                                println!("[LRCLIB] Exact match found: {} lines (id: {}, \"{}\")", count, id, t_name);
                                *current_lrclib_id.lock().await = Some(id);
                                *current_netease_id.lock().await = None;
                                *lrc_store.lock().await = parsed;
                                let _ = app_handle.emit("lrclib-status", serde_json::json!({
                                    "status": "active",
                                    "source": "lrclib",
                                    "lines": count
                                }));
                                let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                                    "status": "active",
                                    "message": format!("LRCLIB: {}", t_name)
                                }));
                                return;
                            }
                        }
                    }
                }
            }
        }

        // Step 2: Search with artist + track or track alone
        let query_str = if !artist.is_empty() { format!("{} {}", artist, track) } else { track.clone() };
        let search_url = format!("https://lrclib.net/api/search?q={}", url_encode(&query_str));
        if let Ok(resp) = client.get(&search_url).header("User-Agent", "YouTubeMusicLyricsOverlay/0.1").send().await {
            if resp.status().is_success() {
                if let Ok(results) = resp.json::<Vec<serde_json::Value>>().await {
                    if !results.is_empty() {
                        let max_diff = if duration.map_or(false, |d| d > 0.0) { 4.5 } else { f64::INFINITY };
                        if let Some(best) = pick_best(&results, max_diff) {
                            if let Some((parsed, id, t_name)) = try_use_result(&best) {
                                if SEARCH_ID_COUNTER.load(Ordering::SeqCst) != search_id {
                                    println!("[LRCLIB] ⚠️ Search #{} superseded, ignoring match.", search_id);
                                    return;
                                }

                                let count = parsed.len();
                                println!("[LRCLIB] Search found: {} lines (id: {}, \"{}\")", count, id, t_name);
                                *current_lrclib_id.lock().await = Some(id);
                                *current_netease_id.lock().await = None;
                                *lrc_store.lock().await = parsed;
                                let _ = app_handle.emit("lrclib-status", serde_json::json!({
                                    "status": "active",
                                    "source": "lrclib",
                                    "lines": count
                                }));
                                let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                                    "status": "active",
                                    "message": format!("LRCLIB: {}", t_name)
                                }));
                                return;
                            }
                        }
                    }
                }
            }
        }
    }

    if SEARCH_ID_COUNTER.load(Ordering::SeqCst) == search_id {
        println!("[LRCLIB] All search pairs exhausted.");
        let _ = app_handle.emit("lrclib-status", serde_json::json!({ "status": "not_found" }));
        let _ = app_handle.emit("ai-sync-status", serde_json::json!({ "status": "error", "message": "未找到候选歌词" }));
    }
}


async fn run_cdp_session(
    app_handle: AppHandle,
    ws_url: &str,
    current_port: u16,
    lyric_cmd_rx: &mut tokio::sync::mpsc::UnboundedReceiver<LyricCommand>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (mut ws_stream, _) = connect_async(ws_url).await?;
    println!("[CDP] WebSocket connected to: {}", ws_url);

    // Enable Network
    let enable_msg = serde_json::json!({
        "id": CDP_ID.fetch_add(1, Ordering::SeqCst),
        "method": "Network.enable",
        "params": {}
    });
    ws_stream.send(Message::Text(enable_msg.to_string())).await?;

    // Remove any stale injected styles to keep YouTube Music fully visible & responsive
    let opt_msg = serde_json::json!({
        "id": CDP_ID.fetch_add(1, Ordering::SeqCst),
        "method": "Runtime.evaluate",
        "params": {
            "expression": r#"(() => {
                try {
                    const s = document.getElementById('opt-mem-style');
                    if (s) s.remove();
                } catch(_) {}
            })()"#,
            "returnByValue": false
        }
    });
    ws_stream.send(Message::Text(opt_msg.to_string())).await?;

    let evaluate_script = r#"(() => {
        let title = '';
        const titleEl = document.querySelector('ytmusic-player-bar .title, ytmusic-player-bar yt-formatted-string.title, ytmusic-player-bar .content-info-wrapper .title, ytmusic-player-bar .middle-controls .title');
        if (titleEl) {
            title = (titleEl.innerText || titleEl.textContent || '').trim();
        }
        if (!title && navigator.mediaSession && navigator.mediaSession.metadata && navigator.mediaSession.metadata.title) {
            title = navigator.mediaSession.metadata.title.trim();
        }

        let artist = '';
        const bylineEl = document.querySelector('ytmusic-player-bar .byline, ytmusic-player-bar yt-formatted-string.byline, ytmusic-player-bar .content-info-wrapper .byline, ytmusic-player-bar .subtitle');
        if (bylineEl) {
            const rawArtist = (bylineEl.innerText || bylineEl.textContent || '').trim().split('\n')[0].trim();
            artist = rawArtist.split(/[·•]/)[0].trim();
        }
        if (!artist && navigator.mediaSession && navigator.mediaSession.metadata && navigator.mediaSession.metadata.artist) {
            artist = navigator.mediaSession.metadata.artist.trim();
        }

        let artwork = '';
        if (navigator.mediaSession && navigator.mediaSession.metadata && Array.isArray(navigator.mediaSession.metadata.artwork) && navigator.mediaSession.metadata.artwork.length > 0) {
            const list = navigator.mediaSession.metadata.artwork;
            artwork = list[list.length - 1].src || '';
        }
        if (!artwork) {
            const imgEl = document.querySelector('ytmusic-player-bar .image, ytmusic-player-bar img, #thumbnail img');
            artwork = imgEl ? (imgEl.src || '') : '';
        }
        if (artwork) {
            artwork = artwork.replace(/=w\d+-h\d+[^?#]*/, '=w800-h800-l90-rj');
            artwork = artwork.replace(/=s\d+[^?#]*/, '=s800');
        }

        const player = document.querySelector('#movie_player');
        const video = document.querySelector('video');

        let isPlaying = false;
        if (player && typeof player.getPlayerState === 'function') {
            const st = player.getPlayerState();
            isPlaying = (st === 1 || st === 3);
        } else if (video) {
            isPlaying = !video.paused;
        }
        if (!isPlaying && navigator.mediaSession && navigator.mediaSession.playbackState === 'playing') {
            isPlaying = true;
        }

        const playerDuration = player && typeof player.getDuration === 'function' ? player.getDuration() : (video ? video.duration : null);

        let preciseTime = null;
        if (player && typeof player.getCurrentTime === 'function') {
            preciseTime = player.getCurrentTime();
            if (typeof player.setPlaybackQualityRange === 'function') {
                try { player.setPlaybackQualityRange('tiny', 'tiny'); } catch(_) {}
            }
        } else if (video) {
            preciseTime = video.currentTime;
        }

        const timeInfoEl = document.querySelector('ytmusic-player-bar .time-info, ytmusic-player-bar #time-info');
        let timeText = timeInfoEl ? (timeInfoEl.innerText || timeInfoEl.textContent || '').trim() : '';
        if (!timeText && playerDuration && playerDuration > 0) {
            const cur = preciseTime || 0;
            const fmt = (s) => `${Math.floor(s / 60)}:${Math.floor(s % 60).toString().padStart(2, '0')}`;
            timeText = `${fmt(cur)} / ${fmt(playerDuration)}`;
        }

        let isrc = '';
        try {
            const pr = player && typeof player.getPlayerResponse === 'function' ? player.getPlayerResponse() : null;
            if (pr) {
                if (pr.microformat && pr.microformat.playerMicroformatRenderer && pr.microformat.playerMicroformatRenderer.isrc) {
                    isrc = pr.microformat.playerMicroformatRenderer.isrc;
                }
                if (!isrc) {
                    const isrcRe = /^[A-Z]{2}[A-Z0-9]{3}\d{7}$/;
                    const searchIsrc = (obj, depth) => {
                        if (!obj || depth > 4 || isrc) return;
                        if (typeof obj === 'string' && isrcRe.test(obj)) {
                            isrc = obj;
                            return;
                        }
                        if (typeof obj === 'object') {
                            for (const k of Object.keys(obj)) {
                                searchIsrc(obj[k], depth + 1);
                                if (isrc) return;
                            }
                        }
                    };
                    searchIsrc(pr, 0);
                }
            }
        } catch(_) {}

        let videoId = '';
        try {
            if (player && typeof player.getVideoData === 'function') {
                const vd = player.getVideoData();
                if (vd && vd.video_id) videoId = vd.video_id;
            }
            if (!videoId) {
                const pr = player && typeof player.getPlayerResponse === 'function' ? player.getPlayerResponse() : null;
                if (pr && pr.videoDetails && pr.videoDetails.videoId) {
                    videoId = pr.videoDetails.videoId;
                }
            }
            if (!videoId) {
                const urlParams = new URLSearchParams(window.location.search);
                videoId = urlParams.get('v') || '';
            }
        } catch(_) {}

        const metadata = {
            title: title,
            artist: artist,
            videoId: videoId,
            isrc: isrc,
            timeText: timeText,
            artwork: artwork,
            isPlaying: isPlaying,
            playerDuration: playerDuration
        };

        const root = document.querySelector('ytmusic-lyrics-renderer');
        let synced = null;
        if (root) {
            const lineElements = root.querySelectorAll('ytmusic-lyrics-line-renderer, ytmusic-transcript-line-renderer, .lyrics-line, .line');
            const lines = [];
            let currentLine = '';
            let nextLine = '';
            let activeIdx = 0;
            lineElements.forEach((el, idx) => {
                const text = el.innerText.trim();
                if (text) {
                    lines.push(text);
                    if (el.classList.contains('active') || el.classList.contains('current') || el.getAttribute('focused') !== null) {
                        currentLine = text;
                        activeIdx = idx;
                        if (lineElements[idx + 1]) nextLine = lineElements[idx + 1].innerText.trim();
                    }
                }
            });
            if (lines.length > 0) {
                synced = { current: currentLine, next: nextLine, all: lines, index: activeIdx, total: lines.length };
            }
        }

        let captions = null;
        const captionSegments = document.querySelectorAll('.ytp-caption-segment');
        if (captionSegments.length > 0) {
            captions = Array.from(captionSegments).map(el => el.innerText.trim()).filter(Boolean).join(' ');
        }

        return { metadata, synced, captions, preciseTime };
    })()"#;

    let mut poll_interval = tokio::time::interval(Duration::from_millis(250));

    let mut current_video_id = String::new();
    let mut current_title = String::new();
    let mut current_artist = String::new();
    let mut current_song_start_time = std::time::Instant::now();
    let mut last_effective_sec: f64 = 0.0;
    let mut last_live_dur: f64 = 0.0;
    let current_isrc = Arc::new(Mutex::new(Option::<String>::None));
    let current_duration = Arc::new(Mutex::new(Option::<f64>::None));
    let mut empty_eval_count: usize = 0;
    let mut check_counter: u64 = 0;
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

    loop {
        tokio::select! {
            cmd = lyric_cmd_rx.recv() => {
                if let Some(cmd) = cmd {
                    match cmd {
                        LyricCommand::MediaPlayPause => {
                            let script = r#"(() => {
                                const player = document.querySelector('#movie_player');
                                const video = document.querySelector('video');
                                if (player && typeof player.getPlayerState === 'function') {
                                    if (player.getPlayerState() === 1) { player.pauseVideo(); } else { player.playVideo(); }
                                } else if (video) {
                                    if (video.paused) { video.play(); } else { video.pause(); }
                                } else {
                                    const playBtn = document.querySelector('#play-pause-button');
                                    if (playBtn) playBtn.click();
                                }
                            })()"#;
                            let eval_msg = serde_json::json!({
                                "id": CDP_ID.fetch_add(1, Ordering::SeqCst),
                                "method": "Runtime.evaluate",
                                "params": { "expression": script, "returnByValue": false }
                            });
                            let _ = ws_stream.send(Message::Text(eval_msg.to_string())).await;
                        }
                        LyricCommand::MediaNext => {
                            let script = r#"(() => {
                                const player = document.querySelector('#movie_player');
                                if (player && typeof player.nextVideo === 'function') {
                                    player.nextVideo();
                                } else {
                                    const nextBtn = document.querySelector('.next-button');
                                    if (nextBtn) nextBtn.click();
                                }
                            })()"#;
                            let eval_msg = serde_json::json!({
                                "id": CDP_ID.fetch_add(1, Ordering::SeqCst),
                                "method": "Runtime.evaluate",
                                "params": { "expression": script, "returnByValue": false }
                            });
                            let _ = ws_stream.send(Message::Text(eval_msg.to_string())).await;
                        }
                        LyricCommand::MediaPrev => {
                            let script = r#"(() => {
                                const player = document.querySelector('#movie_player');
                                if (player && typeof player.previousVideo === 'function') {
                                    player.previousVideo();
                                } else {
                                    const prevBtn = document.querySelector('.previous-button');
                                    if (prevBtn) prevBtn.click();
                                }
                            })()"#;
                            let eval_msg = serde_json::json!({
                                "id": CDP_ID.fetch_add(1, Ordering::SeqCst),
                                "method": "Runtime.evaluate",
                                "params": { "expression": script, "returnByValue": false }
                            });
                            let _ = ws_stream.send(Message::Text(eval_msg.to_string())).await;
                        }
                        LyricCommand::MediaSeek(sec) => {
                            let script = format!(r#"(() => {{
                                const player = document.querySelector('#movie_player');
                                const video = document.querySelector('video');
                                if (player && typeof player.seekTo === 'function') {{
                                    player.seekTo({}, true);
                                }} else if (video) {{
                                    video.currentTime = {};
                                }}
                            }})()"#, sec, sec);
                            let eval_msg = serde_json::json!({
                                "id": CDP_ID.fetch_add(1, Ordering::SeqCst),
                                "method": "Runtime.evaluate",
                                "params": { "expression": script, "returnByValue": false }
                            });
                            let _ = ws_stream.send(Message::Text(eval_msg.to_string())).await;
                        }
                        LyricCommand::ForceNetease => {
                            if !current_title.is_empty() {
                                println!("[CDP] Shortcut triggered (Ctrl+Alt+Y): Force Tier 1 Pipeline & delete cache for '{}' ({})", current_title, current_video_id);
                                if !current_video_id.is_empty() {
                                    let _ = crate::cache::delete_cache(&current_video_id);
                                }
                                let active_src = current_active_source.lock().await.clone().unwrap_or_default();
                                if active_src == "isrc_syllables" {
                                    println!("[CDP] Blacklisting ISRC for this track session");
                                    skip_isrc.store(true, Ordering::SeqCst);
                                } else if active_src == "better_lyrics" {
                                    println!("[CDP] Blacklisting Better Lyrics for this track session");
                                    skip_better_lyrics.store(true, Ordering::SeqCst);
                                } else if active_src == "kugou_krc" {
                                    if let Some(ref h) = *current_kugou_hash.lock().await {
                                        println!("[CDP] Blacklisting Kugou Hash: {} and fetching next", h);
                                        skipped_kugou.lock().await.push(h.clone());
                                    }
                                }
                                if let Some(id) = *current_netease_id.lock().await {
                                    println!("[CDP] Skipping current Netease ID: {} and fetching next", id);
                                    skipped_netease.lock().await.push(id);
                                }
                                if let Some(id) = *current_lrclib_id.lock().await {
                                    skipped_lrclib.lock().await.push(id);
                                }
                                let search_id = SEARCH_ID_COUNTER.fetch_add(1, Ordering::SeqCst) + 1;
                                fetch_hybrid_lyrics(
                                    app_handle.clone(),
                                    search_id,
                                    current_isrc.clone(),
                                    current_title.clone(),
                                    current_artist.clone(),
                                    current_duration.clone(),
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
                        LyricCommand::ForceLrclib => {
                            if !current_title.is_empty() {
                                println!("[CDP] Shortcut triggered: Force LRCLIB for '{}'", current_title);
                                if let Some(id) = *current_lrclib_id.lock().await {
                                    println!("[CDP] Skipping current LRCLIB ID: {} and fetching next", id);
                                    skipped_lrclib.lock().await.push(id);
                                }
                                let search_id = SEARCH_ID_COUNTER.fetch_add(1, Ordering::SeqCst) + 1;
                                let cur_dur = *current_duration.lock().await;
                                fetch_lrclib_lyrics(
                                    app_handle.clone(),
                                    search_id,
                                    current_title.clone(),
                                    current_artist.clone(),
                                    cur_dur,
                                    lrc_lines.clone(),
                                    is_fetching.clone(),
                                    skipped_lrclib.clone(),
                                    current_lrclib_id.clone(),
                                    current_netease_id.clone(),
                                ).await;
                            }
                        }
                        LyricCommand::NextLyrics => {
                            if !current_title.is_empty() {
                                println!("[CDP] Shortcut/Button triggered: Next lyrics candidate for '{}'", current_title);
                                let active_src = current_active_source.lock().await.clone().unwrap_or_default();
                                if active_src == "isrc_syllables" {
                                    println!("[CDP] Blacklisting ISRC for this track session");
                                    skip_isrc.store(true, Ordering::SeqCst);
                                } else if active_src == "better_lyrics" {
                                    println!("[CDP] Blacklisting Better Lyrics for this track session");
                                    skip_better_lyrics.store(true, Ordering::SeqCst);
                                } else if active_src == "kugou_krc" {
                                    if let Some(ref h) = *current_kugou_hash.lock().await {
                                        println!("[CDP] Blacklisting Kugou Hash: {} and fetching next candidate", h);
                                        skipped_kugou.lock().await.push(h.clone());
                                    }
                                }
                                if let Some(id) = *current_netease_id.lock().await {
                                    println!("[CDP] Skipping current Netease ID: {} and fetching next candidate", id);
                                    skipped_netease.lock().await.push(id);
                                } else if let Some(id) = *current_lrclib_id.lock().await {
                                    println!("[CDP] Skipping current LRCLIB ID: {} and fetching next candidate", id);
                                    skipped_lrclib.lock().await.push(id);
                                }
                                let search_id = SEARCH_ID_COUNTER.fetch_add(1, Ordering::SeqCst) + 1;
                                fetch_hybrid_lyrics(
                                    app_handle.clone(),
                                    search_id,
                                    current_isrc.clone(),
                                    current_title.clone(),
                                    current_artist.clone(),
                                    current_duration.clone(),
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
                                    true,
                                ).await;
                            }
                        }
                    }
                }
            }
            _ = poll_interval.tick() => {
                check_counter += 1;
                if check_counter % 8 == 0 {
                    let state = app_handle.state::<crate::AppState>();
                    let current_m = state.runtime_mode.read().map(|m| m.clone()).unwrap_or_default();
                    if current_port == 9223 {
                        let chrome_active = crate::is_chrome_9222_alive().await || crate::is_chrome_process_running();
                        if current_m == "chrome" || (current_m == "dynamic" && chrome_active) {
                            println!("[CDP] Mode is '{}' and Chrome is active -> switching from standalone 9223 to Chrome!", current_m);
                            if current_m == "dynamic" {
                                crate::hide_player_window_internal(&app_handle);
                                if !crate::is_chrome_9222_alive().await {
                                    crate::launch_chrome_debug_with_restore();
                                }
                            }
                            break;
                        }
                    } else if current_port == 9222 {
                        if current_m == "standalone" {
                            println!("[CDP] Mode switched to standalone -> disconnecting Chrome 9222!");
                            break;
                        }
                    }
                }

                let eval_msg = serde_json::json!({
                    "id": CDP_ID.fetch_add(1, Ordering::SeqCst),
                    "method": "Runtime.evaluate",
                    "params": {
                        "expression": evaluate_script,
                        "returnByValue": true
                    }
                });
                if let Err(e) = ws_stream.send(Message::Text(eval_msg.to_string())).await {
                    eprintln!("[CDP] Send eval failed: {}", e);
                    break;
                }
            }
            msg = ws_stream.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                            if let Some(result_val) = val.get("result").and_then(|r| r.get("result")).and_then(|r| r.get("value")) {
                                let meta = result_val.get("metadata");
                                let title = meta.and_then(|m| m.get("title")).and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
                                let artist = meta.and_then(|m| m.get("artist")).and_then(|a| a.as_str()).unwrap_or("").trim().to_string();
                                let video_id = meta.and_then(|m| m.get("videoId")).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                                let isrc = meta.and_then(|m| m.get("isrc")).and_then(|i| i.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                                let time_text = meta.and_then(|m| m.get("timeText")).and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
                                let artwork = meta.and_then(|m| m.get("artwork")).and_then(|a| a.as_str()).unwrap_or("").trim().to_string();
                                let is_playing = meta.and_then(|m| m.get("isPlaying")).and_then(|p| p.as_bool()).unwrap_or(false);
                                let player_duration = meta.and_then(|m| m.get("playerDuration")).and_then(|p| p.as_f64());
                                let precise_time = result_val.get("preciseTime").and_then(|p| p.as_f64());
                                let synced = result_val.get("synced");
                                let captions = result_val.get("captions").and_then(|c| c.as_str());

                                if !title.is_empty() {
                                    empty_eval_count = 0;
                                    // Check if song changed
                                    let norm_title = crate::lang::normalize_for_match(&title);
                                    let norm_cur_title = crate::lang::normalize_for_match(&current_title);
                                    let title_same = !current_title.is_empty() && (norm_title == norm_cur_title || crate::lang::is_title_match(&title, &current_title));
                                    let title_changed = !current_title.is_empty() && !title_same;
                                    let is_first_song = current_title.is_empty();
                                    let artist_changed = artist != current_artist;
                                    let has_lyrics = !lrc_lines.lock().await.is_empty();

                                    // Detect video_id switch (e.g. from MV to pure song)
                                    let id_changed = !video_id.is_empty() && !current_video_id.is_empty() && video_id != current_video_id;
                                    let switched_within_15s = id_changed && current_song_start_time.elapsed().as_secs() <= 15;

                                    // Parse total duration from timeText or playerDuration
                                    // Guard against stale timeText lingering from previous track when title just changed
                                    let parsed_dur = if let Some(dur) = parse_duration_text(&time_text) {
                                        let elapsed_in_text = parse_time_text(&time_text);
                                        if title_changed && elapsed_in_text > 15.0 && precise_time.unwrap_or(0.0) < 3.0 {
                                            None // DOM timeText is still lingering from the old song!
                                        } else {
                                            Some(dur)
                                        }
                                    } else if let Some(dur) = player_duration {
                                        if dur > 0.0 { Some(dur) } else { None }
                                    } else {
                                        None
                                    };

                                    if is_first_song || title_changed || (artist_changed && !has_lyrics) || switched_within_15s || (id_changed && !title_same) {
                                        // ─────────────────────────────────────────────────────────────
                                        // 铁律保存条件：整首歌播放完毕（距离结尾<=2.5s），或在最后10秒内手动切歌
                                        // ─────────────────────────────────────────────────────────────
                                        let prev_id = current_video_id.clone();
                                        let prev_title = current_title.clone();
                                        let prev_artist = current_artist.clone();
                                        let prev_dur = last_live_dur;
                                        let prev_sec = last_effective_sec;
                                        let prev_lines = lrc_lines.lock().await.clone();
                                        let prev_source_name = current_active_source.lock().await.clone();
                                        let prev_offset = app_handle.state::<crate::AppState>().lyrics_offset.load(Ordering::SeqCst);
                                        let prev_kugou_hash = current_kugou_hash.lock().await.clone();
                                        let prev_netease_id = *current_netease_id.lock().await;
                                        let prev_isrc = current_isrc.lock().await.clone();

                                        let finished_naturally = prev_dur > 10.0 && prev_sec >= (prev_dur - 2.5);
                                        let skipped_in_last_10s = prev_dur > 20.0 && (prev_dur - prev_sec) <= 10.0;

                                        if !prev_id.is_empty() && (finished_naturally || skipped_in_last_10s) && !prev_lines.is_empty() {
                                            println!("[Cache] 💾 Auto-saving track '{}' ({}) to cache: finished_naturally={}, skipped_in_last_10s={}, offset={}ms",
                                                prev_title, prev_id, finished_naturally, skipped_in_last_10s, prev_offset);
                                            let (provider, tier, resource_id) = match prev_source_name.as_deref() {
                                                Some("kugou_krc") => ("kugou_krc".to_string(), 1, prev_kugou_hash),
                                                Some("isrc_syllables") => ("isrc_syllables".to_string(), 1, prev_isrc),
                                                Some("better_lyrics") => ("better_lyrics".to_string(), 1, None),
                                                Some("netease") => ("netease".to_string(), 2, prev_netease_id.map(|i| i.to_string())),
                                                Some("lrclib") | Some("lrclib_synced") => ("lrclib".to_string(), 3, None),
                                                _ => ("unknown".to_string(), 2, None),
                                            };
                                            let entry = crate::cache::SongCacheEntry {
                                                video_id: prev_id,
                                                title: prev_title,
                                                artist: prev_artist,
                                                duration: Some(prev_dur),
                                                source: crate::cache::LyricSourceInfo { provider, tier, resource_id },
                                                user_offset: prev_offset,
                                                lyrics: Some(prev_lines),
                                                updated_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
                                            };
                                            let _ = crate::cache::save_cache(&entry);
                                        } else if !prev_id.is_empty() && !is_first_song {
                                            println!("[Cache] ⏩ Skipping cache save for '{}' ({}): played {:.1}s / {:.1}s (did not reach natural end or last 10s)",
                                                prev_title, prev_id, prev_sec, prev_dur);
                                        }

                                        let search_id = SEARCH_ID_COUNTER.fetch_add(1, Ordering::SeqCst) + 1;
                                        println!("[CDP] Detected song (search #{}): \"{}\" by \"{}\" (video_id: \"{}\", ISRC: {:?}, initial dur: {:?})",
                                            search_id, title, artist, video_id, isrc, parsed_dur);
                                        current_video_id = video_id.clone();
                                        current_title = title.clone();
                                        current_artist = artist.clone();
                                        current_song_start_time = std::time::Instant::now();
                                        last_live_dur = parsed_dur.unwrap_or(0.0);
                                        *current_isrc.lock().await = isrc.clone();
                                        *current_duration.lock().await = parsed_dur;
                                        lrc_lines.lock().await.clear();
                                        skipped_netease.lock().await.clear();
                                        skipped_lrclib.lock().await.clear();
                                        skipped_kugou.lock().await.clear();
                                        skip_isrc.store(false, Ordering::SeqCst);
                                        skip_better_lyrics.store(false, Ordering::SeqCst);
                                        *current_netease_id.lock().await = None;
                                        *current_lrclib_id.lock().await = None;
                                        *current_kugou_hash.lock().await = None;
                                        *current_active_source.lock().await = None;

                                        // ─────────────────────────────────────────────────────────────
                                        // 检查当前 video_id 是否存在本地缓存（支持 video_id 与 Title+Artist 双轨回退）
                                        // ─────────────────────────────────────────────────────────────
                                        let cached_entry = if !current_video_id.is_empty() {
                                            crate::cache::load_cache(&current_video_id)
                                                .or_else(|| crate::cache::load_cache_by_title_artist(&current_title, &current_artist))
                                        } else {
                                            crate::cache::load_cache_by_title_artist(&current_title, &current_artist)
                                        };

                                        let mut hit_tier1_cache = false;
                                        if let Some(cached) = cached_entry {
                                            let state = app_handle.state::<crate::AppState>();
                                            state.lyrics_offset.store(cached.user_offset, Ordering::SeqCst);
                                            let _ = app_handle.emit("lyrics-offset-changed", cached.user_offset as f64);

                                            if let Some(lines) = cached.lyrics {
                                                if !lines.is_empty() {
                                                    let count = lines.len();
                                                    let prov = cached.source.provider.clone();
                                                    let tier = cached.source.tier;
                                                    println!("[Cache] ⚡ Hit local cache for '{}' ({}) - provider: {}, tier: {}, offset: {}ms, {} lines",
                                                        current_title, current_video_id, prov, tier, cached.user_offset, count);
                                                    *current_active_source.lock().await = Some(prov.clone());
                                                    if prov == "kugou_krc" {
                                                        *current_kugou_hash.lock().await = cached.source.resource_id.clone();
                                                    } else if prov == "netease" {
                                                        if let Some(ref rid) = cached.source.resource_id {
                                                            *current_netease_id.lock().await = rid.parse::<i64>().ok();
                                                        }
                                                    }
                                                    *lrc_lines.lock().await = lines;
                                                    let _ = app_handle.emit("lrclib-status", serde_json::json!({
                                                        "status": "active",
                                                        "source": prov,
                                                        "lines": count
                                                    }));
                                                    if tier == 1 {
                                                        hit_tier1_cache = true;
                                                    }
                                                }
                                            }
                                        } else {
                                            // Reset lyrics offset to 0 on new uncached song
                                            let state = app_handle.state::<crate::AppState>();
                                            state.lyrics_offset.store(0, Ordering::SeqCst);
                                            let _ = app_handle.emit("lyrics-offset-changed", 0.0);
                                        }

                                        let dur_val = *current_duration.lock().await;
                                        if hit_tier1_cache {
                                            println!("[Cache] 🚀 Tier 1 word-by-word cache loaded instantly (0ms). Bypassing network search.");
                                            let _ = app_handle.emit("ai-sync-status", serde_json::json!({
                                                "status": "idle",
                                                "message": format!("⚡ 本地秒开 (已记忆偏移 {}ms)", app_handle.state::<crate::AppState>().lyrics_offset.load(Ordering::SeqCst))
                                            }));
                                        } else {
                                            // Emit immediate fallback so overlay updates instantly
                                            let _ = app_handle.emit("lyrics-update", serde_json::json!({
                                                "source": "no_lyrics",
                                                "title": current_title,
                                                "artist": current_artist,
                                                "artwork": artwork,
                                                "isPlaying": is_playing,
                                                "current": "",
                                                "next": "",
                                                "all": Vec::<String>::new(),
                                                "index": 0,
                                                "progress": time_text,
                                                "total": 0,
                                                "currentSec": 0.0,
                                                "durationSec": dur_val
                                            }));

                                            fetch_hybrid_lyrics(
                                                app_handle.clone(),
                                                search_id,
                                                current_isrc.clone(),
                                                current_title.clone(),
                                                current_artist.clone(),
                                                current_duration.clone(),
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
                                    } else if title_same {
                                        if artist_changed {
                                            current_artist = artist.clone();
                                        }
                                        if isrc.is_some() && current_isrc.lock().await.is_none() {
                                            *current_isrc.lock().await = isrc.clone();
                                        }
                                        if let Some(dur) = parsed_dur {
                                            *current_duration.lock().await = Some(dur);
                                            last_live_dur = dur;
                                        }
                                    }

                                    // Real-time synchronization tick with accumulated offset
                                    let offset_sec = {
                                        let state = app_handle.state::<crate::AppState>();
                                        state.lyrics_offset.load(Ordering::SeqCst) as f64 / 1000.0
                                    };

                                    let raw_current_sec = if let Some(pt) = precise_time {
                                        if pt > 0.0 { pt } else { parse_time_text(&time_text) }
                                    } else {
                                        parse_time_text(&time_text)
                                    };

                                    let effective_sec = (raw_current_sec + offset_sec).max(0.0);
                                    let live_dur = *current_duration.lock().await;
                                    last_effective_sec = effective_sec;
                                    if let Some(dur) = live_dur {
                                        last_live_dur = dur;
                                    }

                                    let lines = lrc_lines.lock().await;
                                    if !lines.is_empty() {
                                        let active_idx = match lines.iter().rposition(|l| effective_sec >= l.time) {
                                            Some(i) => i,
                                            None => 0,
                                        };

                                        let curr = &lines[active_idx];
                                        let curr_obj = serde_json::json!({
                                            "time": curr.time,
                                            "text": format_lyric_line(&curr.text),
                                            "translation": curr.translation.as_deref().map(format_lyric_line),
                                            "romaji": curr.romaji.as_deref().map(format_lyric_line),
                                            "words": curr.words,
                                        });
                                        let next_obj = lines.get(active_idx + 1).map(|nxt| serde_json::json!({
                                            "time": nxt.time,
                                            "text": format_lyric_line(&nxt.text),
                                            "translation": nxt.translation.as_deref().map(format_lyric_line),
                                            "romaji": nxt.romaji.as_deref().map(format_lyric_line),
                                            "words": nxt.words,
                                        }));
                                        let all_objs: Vec<serde_json::Value> = lines.iter().map(|l| serde_json::json!({
                                            "time": l.time,
                                            "text": format_lyric_line(&l.text),
                                            "translation": l.translation.as_deref().map(format_lyric_line),
                                            "romaji": l.romaji.as_deref().map(format_lyric_line),
                                            "words": l.words,
                                        })).collect();

                                        let payload = serde_json::json!({
                                            "source": "lrclib_synced",
                                            "title": current_title,
                                            "artist": current_artist,
                                            "artwork": artwork,
                                            "isPlaying": is_playing,
                                            "current": curr_obj,
                                            "next": next_obj,
                                            "all": all_objs,
                                            "index": active_idx,
                                            "progress": time_text,
                                            "total": lines.len(),
                                            "currentSec": effective_sec,
                                            "durationSec": live_dur
                                        });
                                        let _ = app_handle.emit("lyrics-update", payload);
                                    } else if let Some(synced_val) = synced.filter(|v| !v.is_null() && v.get("all").map_or(false, |a| a.as_array().map_or(false, |arr| !arr.is_empty()))) {
                                        let mut payload = synced_val.clone();
                                        payload["source"] = serde_json::json!("page_synced");
                                        payload["title"] = serde_json::json!(current_title);
                                        payload["artist"] = serde_json::json!(current_artist);
                                        payload["artwork"] = serde_json::json!(artwork);
                                        payload["isPlaying"] = serde_json::json!(is_playing);
                                        payload["progress"] = serde_json::json!(time_text);
                                        payload["currentSec"] = serde_json::json!(effective_sec);
                                        payload["durationSec"] = serde_json::json!(live_dur);
                                        let _ = app_handle.emit("lyrics-update", payload);
                                    } else if let Some(cap) = captions {
                                        let _ = app_handle.emit("lyrics-update", serde_json::json!({
                                            "source": "video_captions_dom",
                                            "title": current_title,
                                            "artist": current_artist,
                                            "artwork": artwork,
                                            "isPlaying": is_playing,
                                            "current": cap,
                                            "next": "",
                                            "all": [cap],
                                            "index": 0,
                                            "progress": time_text,
                                            "total": 1,
                                            "currentSec": effective_sec,
                                            "durationSec": live_dur
                                        }));
                                    } else {
                                        let _ = app_handle.emit("lyrics-update", serde_json::json!({
                                            "source": "no_lyrics",
                                            "title": current_title,
                                            "artist": current_artist,
                                            "artwork": artwork,
                                            "isPlaying": is_playing,
                                            "current": "",
                                            "next": "",
                                            "all": Vec::<String>::new(),
                                            "index": 0,
                                            "progress": time_text,
                                            "total": 0,
                                            "currentSec": effective_sec,
                                            "durationSec": live_dur
                                        }));
                                    }
                                } else {
                                    empty_eval_count += 1;
                                    if empty_eval_count >= 30 && current_title.is_empty() {
                                        println!("[CDP] ⚠️ 30 consecutive empty song title evaluations. Reconnecting to find actual YouTube Music page...");
                                        break;
                                    }
                                }
                            } else {
                                empty_eval_count += 1;
                                if empty_eval_count >= 30 && current_title.is_empty() {
                                    println!("[CDP] ⚠️ 30 consecutive non-DOM evaluations. Reconnecting to find actual YouTube Music page...");
                                    break;
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        println!("[CDP] Remote Chrome closed connection.");
                        break;
                    }
                    Some(Err(e)) => {
                        eprintln!("[CDP] Stream error: {}", e);
                        break;
                    }
                    _ => {}
                }
            }
        }
    }

    if current_port == 9222 {
        println!("[CDP] Chrome disconnected / closed -> exiting application as requested.");
        std::process::exit(0);
    }

    Ok(())
}
