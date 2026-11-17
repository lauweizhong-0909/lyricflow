#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicLanguage {
    EnglishWestern,
    Chinese,
    Japanese,
    Korean,
}

/// Detects the target language domain of a track based on ISRC country code and text character sets.
pub fn detect_music_language(isrc: Option<&str>, artist: &str, title: &str) -> MusicLanguage {
    // 1. Check ISRC standard country prefix
    if let Some(code) = isrc {
        let clean = code.trim().to_uppercase();
        if clean.len() >= 2 {
            let cc = &clean[..2];
            match cc {
                "CN" | "TW" | "HK" => return MusicLanguage::Chinese,
                "JP" => return MusicLanguage::Japanese,
                "KR" => return MusicLanguage::Korean,
                "US" | "GB" | "CA" | "AU" | "DE" | "FR" | "ES" | "IT" | "NL" | "SE" | "NZ" | "IE" => {
                    return MusicLanguage::EnglishWestern;
                }
                _ => {}
            }
        }
    }

    // 2. Character set inspection
    let combined = format!("{} {}", artist, title);

    // Japanese Hiragana / Katakana (unmistakable Japanese)
    for c in combined.chars() {
        if ('\u{3040}'..='\u{309F}').contains(&c) || ('\u{30A0}'..='\u{30FF}').contains(&c) {
            return MusicLanguage::Japanese;
        }
    }

    // Korean Hangul Syllables and Jamo
    for c in combined.chars() {
        if ('\u{AC00}'..='\u{D7AF}').contains(&c) || ('\u{1100}'..='\u{11FF}').contains(&c) {
            return MusicLanguage::Korean;
        }
    }

    // Chinese Hanzi
    for c in combined.chars() {
        if ('\u{4E00}'..='\u{9FFF}').contains(&c) {
            return MusicLanguage::Chinese;
        }
    }

    // 3. Romanized Japanese keywords & voice tags
    let lower_combined = combined.to_lowercase();
    let jp_romanized_tags = [
        "hanyougata", "utahime", "kotuki", "hatsune", "miku", "kagamine", "megurine",
        "vocaloid", "project sekai", "bandori", "hololive", "nijisanji", "aniplex",
        "lantis", "king records", "ponycanyon", "toho animation", "kadokawa", "(vo.", "(cv.",
    ];
    for tag in jp_romanized_tags {
        if lower_combined.contains(tag) {
            return MusicLanguage::Japanese;
        }
    }

    MusicLanguage::EnglishWestern
}

/// Normalizes a song title or filename for similarity matching.
/// Strips bracketed metadata, symbols, punctuation, and whitespace.
pub fn normalize_for_match(s: &str) -> String {
    let lower = s.to_lowercase();
    // Strip parenthesized / bracketed tags: (feat. ...), (Cover), [MV], 【3DMV】, etc.
    let re_parens = regex::Regex::new(r"[\(\[\{（【「『［《][^()\[\]{}（）【】「」』］》]*[\)\]\}）】」』］》]").unwrap();
    let stripped = re_parens.replace_all(&lower, " ");

    let mut res = String::new();
    for c in stripped.chars() {
        if c.is_alphanumeric()
            || ('\u{3040}'..='\u{309F}').contains(&c) // Hiragana
            || ('\u{30A0}'..='\u{30FF}').contains(&c) // Katakana
            || ('\u{4E00}'..='\u{9FFF}').contains(&c) // CJK Ideographs
            || ('\u{AC00}'..='\u{D7AF}').contains(&c) // Hangul
        {
            res.push(c);
        }
    }
    res
}

/// Determines whether a search result's title is an acceptable match for the target song title.
pub fn is_title_match(target: &str, candidate: &str) -> bool {
    let t_norm = normalize_for_match(target);
    let c_norm = normalize_for_match(candidate);

    if t_norm.is_empty() || c_norm.is_empty() {
        return false;
    }

    if t_norm == c_norm {
        return true;
    }

    if t_norm.contains(&c_norm) || c_norm.contains(&t_norm) {
        return true;
    }

    // Character overlap ratio check for titles with length >= 3
    let t_len = t_norm.chars().count();
    let c_len = c_norm.chars().count();
    if t_len >= 3 && c_len >= 3 {
        let c_chars: Vec<char> = c_norm.chars().collect();
        let mut match_chars = 0;
        for tc in t_norm.chars() {
            if c_chars.contains(&tc) {
                match_chars += 1;
            }
        }
        let ratio = (match_chars as f64) / (t_len.max(c_len) as f64);
        if ratio >= 0.75 {
            return true;
        }
    }

    false
}

