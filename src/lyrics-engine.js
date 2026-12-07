/**
 * lyrics-engine.js
 * Multi-source lyrics search & synchronization engine.
 * Priority pipeline:
 * 1. 网易云 (Netease) -> LRC, translation, romaji, yrc
 * 2. QQ 音乐 (QQ) -> LRC & translation
 * 3. Apple Music TTML (BiniLyrics) -> Full syllable/word-by-word synced timestamps!
 *    * Automatically fetches Chinese translation & Romanization from Netease if missing!
 * 4. LRCLIB -> Global fallback
 * 
 * Features:
 * - Instrumental gap detection (Intros, interludes > 4.5s, outros) with animated 🎵 note
 * - 50% Sørensen–Dice coefficient anti-mismatch algorithm
 * - ISRC extraction
 * - High-precision TTML word-level parser
 */

(function () {
  let skippedLyricIds = new Set();
  let officialReferenceLyricsText = '';

  function cleanTrackName(title) {
    if (!title) return '';
    let t = title;

    // Phase 1: Strip leading bracket tags
    t = t.replace(/^(\s*【[^】]*】\s*)+/g, '').trim();
    t = t.replace(/^(\s*［[^］]*］\s*)+/g, '').trim();

    // Phase 2: Strip full-width brackets anywhere
    t = t.replace(/\s*（[^）]*）\s*/g, ' ').trim();
    t = t.replace(/\s*【[^】]*】\s*/g, ' ').trim();

    // Phase 3: Strip ASCII parentheses/brackets with metadata
    t = t.replace(/\s*\([^)]*[；『』「」《》][^)]*\)\s*/g, ' ').trim();
    t = t.replace(/\s*\(\s*(?:prod\.?|composed|arranged|written|music|lyrics)\s+by\b[^)]*\)\s*/ig, ' ').trim();
    t = t.replace(/\s*\(\s*[^)]*(?:歌ってみた|うたってみた|弾いてみた|踊ってみた|叩いてみた|演奏してみた|カバー)[^)]*\)\s*/g, ' ').trim();
    t = t.replace(/\s*\[[^\]]*(?:PV|MV|付き|Full|Short|ver\.|Ver\.|VER)[^\]]*\]\s*/ig, ' ').trim();
    t = t.replace(/\s*\[\s*(?:Official\s+)?(?:Music\s+)?(?:Video|MV|M\/V|Audio|Lyric\s*Video|Visualizer|Lyrics?|HD|HQ|4K|1080p|60fps)\s*\]\s*/ig, ' ').trim();

    // Phase 4: Strip separators and trailing credits
    t = t.replace(/\s*\|.*$/, '').trim();
    t = t.replace(/\s*[\/／]\s*.+$/, '').trim();
    t = t.replace(/\s*[-\u2013\u2014]\s*(?:Covered|Cover|Sang|Sung|Performed|Remix|Reloaded)\s+by\b.+$/i, '').trim();
    t = t.replace(/\s*[-\u2013\u2014]\s*(?:歌：|歌:).+$/i, '').trim();

    // Phase 5: Strip feat/with/collab credits
    t = t.replace(/\s*\(\s*(?:feat\.?|ft\.?|with|duet\s+with|starring)\s+[^)]*\)\s*/ig, ' ').trim();
    t = t.replace(/\s*\[\s*(?:feat\.?|ft\.?|with)\s+[^\]]*\]\s*/ig, ' ').trim();
    t = t.replace(/\s*(?:feat\.?|ft\.)\s*.+$/i, '').trim();

    // Phase 6: Strip cover/version labels
    t = t.replace(/\s+(?:COVER|カバー)\s*$/i, '').trim();
    t = t.replace(/\s*[-\u2013\u2014]\s*[Cc]over(?:ed)?\s+by\s*.+$/i, '').trim();
    t = t.replace(/\s*\(\s*[Cc]over(?:ed)?\s*(?:by\s*.+?)?\s*\)\s*$/i, '').trim();

    // Phase 7: Strip version/arrangement suffixes
    t = t.replace(/\s*-?\s*Reloaded\s*-?\s*/ig, ' ').trim();
    t = t.replace(/\s+(?:piano|acoustic|jazz|orchestra|symphonic|rock|EDM|lo-?fi|8-?bit)\s+(?:ver\.?|version|arrange(?:ment)?)\s*/ig, ' ').trim();
    t = t.replace(/\s*\(\s*(?:piano|acoustic|jazz|orchestra|symphonic|rock|EDM|lo-?fi|8-?bit)\s*(?:ver\.?|version|arrange(?:ment)?)?\s*\)\s*/ig, ' ').trim();
    t = t.replace(/\s*\[\s*(?:piano|acoustic|jazz|orchestra|symphonic|rock|EDM|lo-?fi|8-?bit)\s*(?:ver\.?|version|arrange(?:ment)?)?\s*\]\s*/ig, ' ').trim();
    t = t.replace(/\s*\(\s*ver\.?\s*[^)]*\)\s*/ig, ' ').trim();

    // Phase 8: Strip YouTube video suffixes
    t = t.replace(/\s*[\(\[\{]?\s*(?:Official\s+)?(?:Music\s+)?(?:Video|MV|M\/V|Audio|Lyric\s*Video|Visualizer)\s*[\)\]\}]?\s*$/i, '').trim();
    t = t.replace(/\s+(?:Official\s+Music\s+Video|Official\s+Video|Music\s+Video|MV|PV|3DMV|Audio|AMV|MAD)\s*$/i, '').trim();
    t = t.replace(/\s*[\(\[\{]\s*(?:Live|Acoustic|Original\s+Version|Instrumental|Inst\.?|Remix|Cover|Karaoke|Off\s*Vocal|TV\s*Size|Game\s*Size|Movie\s*Size|Full\s*Size|Short\s*Size)\s*[\)\]\}]\s*$/i, '').trim();

    // Phase 9: Strip utaite/cover specific patterns
    t = t.replace(/\s*(?:歌ってみた|うたってみた|弾いてみた|踊ってみた|叩いてみた|演奏してみた)\s*/g, ' ').trim();
    t = t.replace(/^.*?\\s+(?:が歌う|が歌った|を歌ってみた)\\s*/g, '').trim();

    // Phase 10: Final cleanup
    t = t.replace(/\\s{2,}/g, ' ').trim();
    t = t.replace(/^[\\s\\-\\u2013\\u2014.·]+|[\\s\\-\\u2013\\u2014.·]+$/g, '').trim();

    return t || title;
  }

  function formatLyricLine(text) {
    if (!text) return '';
    const trimmed = text.trim();
    if (!trimmed) return '';
    
    const interludeRegex = /^\[(music|instrumental|interlude|bgm|间奏|演奏|intro|outro)\]$/i;
    const parenRegex = /^\((music|instrumental|interlude|bgm|间奏|演奏|intro|outro)\)$/i;
    
    if (interludeRegex.test(trimmed) || parenRegex.test(trimmed)) {
      return '♪';
    }
    
    const lower = trimmed.toLowerCase();
    if (lower === 'instrumental' || lower === 'music' || lower === '间奏' || lower === '演奏' || lower === 'interlude' || lower === 'intro' || lower === 'outro' || lower === '🎵' || lower === '♪') {
      return '♪';
    }
    
    return trimmed;
  }

  // ── Helper: Estimate sung duration for a line without word timestamps ────
  function estimateLineSungDuration(line) {
    if (!line) return 3.5;
    if (Array.isArray(line.words) && line.words.length > 0) {
      const lastWord = line.words[line.words.length - 1];
      if (lastWord && typeof lastWord.end === 'number' && typeof line.time === 'number' && lastWord.end > line.time) {
        return lastWord.end - line.time;
      }
    }
    if (typeof line.endTime === 'number' && typeof line.time === 'number' && line.endTime > line.time) {
      return line.endTime - line.time;
    }
    if (typeof line.duration === 'number' && line.duration > 0) {
      return line.duration;
    }
    const text = (line.text || '').trim();
    if (!text) return 3.0;
    const cjkMatches = text.match(/[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uac00-\ud7af]/g);
    const cjkCount = cjkMatches ? cjkMatches.length : 0;
    const latinWords = text
      .replace(/[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uac00-\ud7af]/g, ' ')
      .trim()
      .split(/\s+/)
      .filter(Boolean).length;
    const est = cjkCount * 0.32 + latinWords * 0.42 + 0.6;
    return Math.min(7.5, Math.max(2.5, est));
  }

  // ── Gap / Instrumental Detection ──────────────────────────────────────────
  function detectAndInsertInstrumentals(lines, totalDuration = 0) {
    if (!Array.isArray(lines) || lines.length === 0) return lines;

    // 1. Normalize existing lines
    const cleaned = [];
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      const text = (typeof line === 'string' ? line : (line.text || '')).trim();
      const isInst = (
        (line && line.isInstrumental) ||
        text === '🎵' ||
        text === '♪' ||
        /^[·.•…~—\-\s]{2,}$/.test(text) ||
        /^[（\(\[\{【](?:music|instrumental|interlude|bgm|solo|guitar solo|intro|outro|间奏|间奏中|間奏|간주|演奏|伴奏|独奏|吉他独奏|小提琴独奏|钢琴独奏|纯音乐|前奏|尾奏)[）\)\]\}】]$/i.test(text) ||
        /^(?:music|instrumental|interlude|bgm|solo|guitar solo|intro|outro|间奏|间奏中|间奏独白|间奏伴奏|間奏|間奏中|간주|간주중|演奏|伴奏|独奏|吉他独奏|小提琴独奏|钢琴独奏|纯音乐|前奏|尾奏)$/i.test(text)
      );

      const obj = (typeof line === 'string') ? { text, time: 0 } : { ...line, text };
      if (isInst) {
        obj.text = '♪';
        obj.isInstrumental = true;
        obj.words = [];
      }
      cleaned.push(obj);
    }

    const result = [];

    // 2. Intro detection (silence before first sung line)
    // Insert intro ♪ only if there is at least 7.0s of genuine intro before the first sung line
    const firstSungIdx = cleaned.findIndex(l => !l.isInstrumental && typeof l.time === 'number');
    if (firstSungIdx !== -1) {
      const firstSung = cleaned[firstSungIdx];
      const alreadyHasIntro = cleaned.slice(0, firstSungIdx).some(l => l.isInstrumental);
      if (!alreadyHasIntro && firstSung.time >= 7.0) {
        const introEnd = Math.max(1.0, firstSung.time - 1.0);
        result.push({
          time: 0,
          endTime: introEnd,
          duration: introEnd,
          text: '♪',
          isInstrumental: true,
          words: []
        });
      }
    }

    // 3. Middle lines & Interlude detection
    for (let i = 0; i < cleaned.length; i++) {
      const cur = cleaned[i];

      if (cur.isInstrumental) {
        const next = cleaned[i + 1];
        if (next && typeof next.time === 'number' && typeof cur.time === 'number') {
          const span = next.time - cur.time;
          // Skip spurious tiny instrumental blips (< 2.5s) between sung lines
          if (span < 2.5) continue;
          cur.endTime = Math.max(cur.time + 1.0, next.time - 0.4);
          cur.duration = cur.endTime - cur.time;
        } else if (totalDuration > 0 && typeof cur.time === 'number' && totalDuration > cur.time) {
          cur.endTime = totalDuration;
          cur.duration = Math.max(1.0, totalDuration - cur.time);
        }
        result.push(cur);
        continue;
      }

      // Compute accurate sung end time of current line
      const next = cleaned[i + 1];
      const hasNextTime = next && typeof next.time === 'number' && typeof cur.time === 'number';
      let sungEnd = cur.time;
      const hasWords = Array.isArray(cur.words) && cur.words.length > 0;
      if (hasWords) {
        const lastWord = cur.words[cur.words.length - 1];
        if (lastWord && typeof lastWord.end === 'number' && lastWord.end > cur.time) {
          sungEnd = lastWord.end;
        }
      } else if (typeof cur.endTime === 'number' && cur.endTime > cur.time) {
        sungEnd = cur.endTime;
      } else if (typeof cur.duration === 'number' && cur.duration > 0) {
        sungEnd = cur.time + cur.duration;
      }

      // Clamp anomalous word end times so they never exceed the next line's start
      if (hasNextTime && sungEnd > next.time) {
        sungEnd = next.time;
      }

      // Preserve full sung duration on the current line (never cut off words before singing finishes)
      if (sungEnd > cur.time) {
        cur.endTime = sungEnd;
        cur.duration = sungEnd - cur.time;
      }

      result.push(cur);

      // Check if an interlude break should be inserted before the next line
      if (hasNextTime && !next.isInstrumental) {
        const rawGap = next.time - cur.time;

        if (hasWords && sungEnd > cur.time) {
          // Word-synced lyrics (KRC / TTML / YRC): exact end time is known.
          // Require >= 11.0s of pure silence after last word, with a generous 2.0s vocal tail buffer
          // so held notes / vibrato / slight offsets are NEVER cut off as an instrumental break.
          const silenceGap = next.time - sungEnd;
          if (silenceGap >= 11.0) {
            const interludeStart = sungEnd + 2.0;
            const interludeEnd = next.time - 1.2;
            if (interludeEnd - interludeStart >= 6.0) {
              result.push({
                time: interludeStart,
                endTime: interludeEnd,
                duration: interludeEnd - interludeStart,
                text: '♪',
                isInstrumental: true,
                words: []
              });
            }
          }
        } else {
          // Line-level LRC without word timestamps: be conservative so slow/held vocal lines
          // are NEVER interrupted mid-singing. Only insert ♪ for genuine long breaks (>= 16.0s).
          if (rawGap >= 16.0) {
            const estDur = estimateLineSungDuration(cur);
            const safeHold = Math.min(10.0, Math.max(6.5, estDur + 2.5));
            const interludeStart = cur.time + safeHold;
            const interludeEnd = next.time - 1.2;
            if (interludeEnd - interludeStart >= 5.5) {
              cur.duration = safeHold;
              cur.endTime = interludeStart;
              result.push({
                time: interludeStart,
                endTime: interludeEnd,
                duration: interludeEnd - interludeStart,
                text: '♪',
                isInstrumental: true,
                words: []
              });
            }
          }
        }
      }
    }

    // 4. Outro detection
    const last = result[result.length - 1];
    if (last && typeof last.time === 'number' && totalDuration > 0 && !last.isInstrumental) {
      const hasLastWords = Array.isArray(last.words) && last.words.length > 0;
      const lastSingingEnd = hasLastWords
        ? (last.time + estimateLineSungDuration(last))
        : (last.time + Math.min(10.0, Math.max(7.0, estimateLineSungDuration(last) + 2.5)));
      if (totalDuration - lastSingingEnd >= 10.0) {
        const outroStart = lastSingingEnd + 2.0;
        if (totalDuration - outroStart >= 5.0) {
          result.push({
            time: outroStart,
            endTime: totalDuration,
            duration: totalDuration - outroStart,
            text: '♪',
            isInstrumental: true,
            words: []
          });
        }
      }
    }

    // 5. Deduplicate any consecutive instrumental lines
    const finalLines = [];
    for (let i = 0; i < result.length; i++) {
      const line = result[i];
      const prev = finalLines[finalLines.length - 1];
      if (line.isInstrumental && prev && prev.isInstrumental) {
        prev.endTime = Math.max(prev.endTime || 0, line.endTime || (line.time + (line.duration || 4.0)));
        prev.duration = Math.max(1.0, prev.endTime - prev.time);
      } else {
        finalLines.push(line);
      }
    }

    return finalLines;
  }

  // ── LRC Parser ────────────────────────────────────────────────────────────
  function parseLrc(lrcText, translationLrc = null, romajiLrc = null, totalDuration = 0) {
    if (!lrcText) return null;

    function parseSingle(text) {
      if (!text) return [];
      const lines = text.split('\n');
      const result = [];
      const timeRegex = /\[(\d+):(\d+)(?:\.(\d+))?\]/g;
      
      for (const line of lines) {
        const trimmed = line.trim();
        if (!trimmed) continue;
        
        let match;
        timeRegex.lastIndex = 0;
        let textContent = trimmed;
        const timestamps = [];
        
        while ((match = timeRegex.exec(trimmed)) !== null) {
          const min = parseInt(match[1], 10);
          const sec = parseInt(match[2], 10);
          const ms = match[3] ? parseInt(match[3].padEnd(3, '0').substring(0, 3), 10) : 0;
          const totalSeconds = min * 60 + sec + ms / 1000;
          timestamps.push(totalSeconds);
          textContent = textContent.replace(match[0], '');
        }
        
        textContent = textContent.trim();
        if (timestamps.length > 0) {
          if (!textContent || textContent === '♪' || textContent === '🎵' || /^\[(music|instrumental|interlude|bgm|间奏|演奏|intro|outro)\]$/i.test(textContent)) {
            for (const time of timestamps) {
              result.push({ time, text: '♪', isInstrumental: true });
            }
          } else {
            for (const time of timestamps) {
              result.push({ time, text: textContent });
            }
          }
        }
      }
      result.sort((a, b) => a.time - b.time);
      return result;
    }

    const mainParsed = parseSingle(lrcText);
    if (mainParsed.length === 0) return null;

    const tParsed = parseSingle(translationLrc);
    const rParsed = parseSingle(romajiLrc);

    for (let i = 0; i < mainParsed.length; i++) {
      const cur = mainParsed[i];
      const next = mainParsed[i + 1];
      const rawGap = next ? (next.time - cur.time) : 4.0;
      cur.duration = rawGap;
      cur.endTime = cur.time + cur.duration;

      if (tParsed.length > 0) {
        const tMatch = tParsed.find(t => Math.abs(t.time - cur.time) < 1.0);
        if (tMatch) cur.translation = tMatch.text;
      }
      if (rParsed.length > 0) {
        const rMatch = rParsed.find(r => Math.abs(r.time - cur.time) < 1.0);
        if (rMatch) cur.romaji = rMatch.text;
      }
    }

    return detectAndInsertInstrumentals(mainParsed, totalDuration);
  }

  // ── High-Precision TTML Word-by-Word Parser ──────────────────────────────
  function parseTTML(ttmlText, translationLrc = null, romajiLrc = null, totalDuration = 0) {
    if (!ttmlText) return null;

    function parseTimeStr(t) {
      if (!t) return 0;
      const parts = t.split(':');
      if (parts.length === 2) return parseFloat(parts[0]) * 60 + parseFloat(parts[1]);
      if (parts.length === 3) return parseFloat(parts[0]) * 3600 + parseFloat(parts[1]) * 60 + parseFloat(parts[2]);
      return parseFloat(t);
    }

    const pRegex = /<p\b[^>]*\bbegin=["']([\d:.]+)["'][^>]*\bend=["']([\d:.]+)["'][^>]*>([\s\S]*?)<\/p>/gi;
    const spanRegex = /<span\b[^>]*\bbegin=["']([\d:.]+)["'][^>]*\bend=["']([\d:.]+)["'][^>]*>([\s\S]*?)<\/span>/gi;

    const lines = [];
    let pMatch;
    while ((pMatch = pRegex.exec(ttmlText)) !== null) {
      const pStart = parseTimeStr(pMatch[1]);
      const pEnd = parseTimeStr(pMatch[2]);
      const innerHtml = pMatch[3];
      const words = [];
      let sMatch;
      while ((sMatch = spanRegex.exec(innerHtml)) !== null) {
        const wStart = parseTimeStr(sMatch[1]);
        const wEnd = parseTimeStr(sMatch[2]);
        const text = sMatch[3].replace(/<[^>]+>/g, '').trim();
        if (text) {
          words.push({
            text,
            start: wStart,
            end: wEnd,
            duration: Math.max(0.05, wEnd - wStart)
          });
        }
      }

      const fullText = words.map(w => w.text).join('') || innerHtml.replace(/<[^>]+>/g, '').trim();
      if (fullText) {
        lines.push({
          time: pStart,
          endTime: pEnd,
          duration: Math.max(0.5, pEnd - pStart),
          text: fullText,
          words: words.length > 0 ? words : null
        });
      }
    }

    if (lines.length === 0) return null;

    // Attach translation/romaji if available
    function parseSimpleLrc(text) {
      if (!text) return [];
      const res = [];
      for (const line of text.split('\n')) {
        const m = line.match(/\[(\d+):(\d+(?:\.\d+)?)\](.*)/);
        if (m) {
          res.push({
            time: parseInt(m[1], 10) * 60 + parseFloat(m[2]),
            text: m[3].trim()
          });
        }
      }
      return res;
    }

    const tParsed = parseSimpleLrc(translationLrc);
    const rParsed = parseSimpleLrc(romajiLrc);

    for (const line of lines) {
      if (tParsed.length > 0) {
        const tMatch = tParsed.find(t => Math.abs(t.time - line.time) < 1.0);
        if (tMatch) line.translation = tMatch.text;
      }
      if (rParsed.length > 0) {
        const rMatch = rParsed.find(r => Math.abs(r.time - line.time) < 1.0);
        if (rMatch) line.romaji = rMatch.text;
      }
    }

    return detectAndInsertInstrumentals(lines, totalDuration);
  }

  // ── Better Lyrics Anti-Mismatch (Dice Coefficient) & ISRC Extraction ──────
  const ISRC_REGEX = /^[A-Z]{2}[A-Z0-9]{3}\d{7}$/;

  function findIsrc(audioTrackData) {
    if (!audioTrackData) return null;
    let match = null;
    function walk(node) {
      if (match || !node) return;
      if (typeof node === "string") {
        if (ISRC_REGEX.test(node)) match = node;
        return;
      }
      if (typeof node === "object") {
        for (const key of Object.keys(node)) {
          walk(node[key]);
          if (match) return;
        }
      }
    }
    walk(audioTrackData);
    return match;
  }

  function stringSimilarity(str1, str2, substringLength = 2) {
    if (!str1 || !str2) return 0;
    str1 = str1.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
    str2 = str2.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
    if (str1 === str2) return 1.0;
    if (str1.length < substringLength || str2.length < substringLength) return 0;

    const map = new Map();
    for (let i = 0; i < str1.length - (substringLength - 1); i++) {
      const sub = str1.substring(i, i + substringLength);
      map.set(sub, (map.get(sub) || 0) + 1);
    }
    let match = 0;
    for (let j = 0; j < str2.length - (substringLength - 1); j++) {
      const sub = str2.substring(j, j + substringLength);
      const count = map.get(sub) || 0;
      if (count > 0) {
        map.set(sub, count - 1);
        match++;
      }
    }
    return (match * 2) / (str1.length + str2.length - (substringLength - 1) * 2);
  }

  function extractPureLyricsText(lrcOrText) {
    if (!lrcOrText) return '';
    if (Array.isArray(lrcOrText)) {
      return lrcOrText.map(l => (typeof l === 'string' ? l : (l?.text || ''))).join(' ');
    }
    return lrcOrText.replace(/\[\d+:\d+(?:\.\d+)?\]/g, ' ').replace(/\s+/g, ' ').trim();
  }

  function setOfficialReferenceLyrics(text) {
    officialReferenceLyricsText = extractPureLyricsText(text);
  }

  function checkSimilarityWithOfficial(candidateText) {
    if (!officialReferenceLyricsText || officialReferenceLyricsText.length < 15) return true;
    const cleanCand = extractPureLyricsText(candidateText);
    if (cleanCand.length < 15) return true;
    const similarity = stringSimilarity(cleanCand, officialReferenceLyricsText);
    return similarity >= 0.50; // Better Lyrics 50% threshold
  }

  // ── Provider 1: Netease API ───────────────────────────────────────────────
  async function searchNeteaseDirect(track, artist, durationSec) {
    try {
      const kw = `${track} ${artist}`.trim();
      const url = `https://music.163.com/api/search/get/web?csrf_token=&hlpretag=&hlposttag=&s=${encodeURIComponent(kw)}&type=1&offset=0&total=true&limit=6`;
      const resp = await fetch(url);
      if (!resp.ok) return null;
      const data = await resp.json();
      const songs = data.result?.songs;
      if (!Array.isArray(songs) || songs.length === 0) return null;

      // Filter best song by duration
      let bestSong = songs[0];
      if (durationSec > 0) {
        let minDiff = 6.0;
        for (const s of songs) {
          const dur = (s.duration || s.dt || 0) / 1000;
          const diff = Math.abs(dur - durationSec);
          if (diff < minDiff) {
            minDiff = diff;
            bestSong = s;
          }
        }
      }

      if (!bestSong || !bestSong.id) return null;
      const lyricResp = await fetch(`https://music.163.com/api/song/lyric?id=${bestSong.id}&lv=1&tv=1&rv=1`);
      if (!lyricResp.ok) return null;
      const lyricData = await lyricResp.json();
      const lrc = lyricData.lrc?.lyric;
      if (!lrc || !lrc.trim()) return null;

      if (!checkSimilarityWithOfficial(lrc)) {
        console.log(`[Anti-Mismatch] Netease rejected "${bestSong.name}" (<50% similarity)`);
        return null;
      }

      const lines = parseLrc(lrc, lyricData.tlyric?.lyric, lyricData.romalrc?.lyric, durationSec);
      return {
        source: 'netease',
        trackName: bestSong.name,
        artistName: bestSong.artists?.map(a => a.name).join(', ') || artist,
        lines,
        translation: lyricData.tlyric?.lyric || null,
        romaji: lyricData.romalrc?.lyric || null
      };
    } catch (e) {
      console.warn('[LyricsEngine] Netease search failed:', e);
      return null;
    }
  }

  // ── Provider 2: QQ Music API ──────────────────────────────────────────────
  async function searchQQMusic(track, artist, durationSec) {
    try {
      const kw = `${track} ${artist}`.trim();
      const searchUrl = `https://c.y.qq.com/soso/fcgi-bin/client_search_cp?w=${encodeURIComponent(kw)}&format=json&n=5`;
      const resp = await fetch(searchUrl);
      if (!resp.ok) return null;
      const data = await resp.json();
      const songs = data.data?.song?.list;
      if (!Array.isArray(songs) || songs.length === 0) return null;

      let bestSong = songs[0];
      if (durationSec > 0) {
        let minDiff = 6.0;
        for (const s of songs) {
          const dur = s.interval || 0;
          const diff = Math.abs(dur - durationSec);
          if (diff < minDiff) {
            minDiff = diff;
            bestSong = s;
          }
        }
      }

      if (!bestSong || !bestSong.songmid) return null;
      const lyricUrl = `https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid=${bestSong.songmid}&format=json&nobase64=1`;
      const lyricResp = await fetch(lyricUrl, { headers: { Referer: 'https://y.qq.com' } });
      if (!lyricResp.ok) return null;
      const lyricData = await lyricResp.json();
      const lrc = lyricData.lyric;
      if (!lrc || !lrc.trim()) return null;

      if (!checkSimilarityWithOfficial(lrc)) {
        console.log(`[Anti-Mismatch] QQ Music rejected "${bestSong.songname}" (<50% similarity)`);
        return null;
      }

      const lines = parseLrc(lrc, lyricData.trans || null, null, durationSec);
      return {
        source: 'qq_music',
        trackName: bestSong.songname,
        artistName: bestSong.singer?.map(s => s.name).join(', ') || artist,
        lines
      };
    } catch (e) {
      console.warn('[LyricsEngine] QQ Music search failed:', e);
      return null;
    }
  }

  // ── Provider 3: Apple Music TTML (BiniLyrics Word-by-Word Sync) ───────────
  async function searchBiniLyricsTTML(track, artist, durationSec) {
    try {
      const cleanTrack = cleanTrackName(track);
      const url = `https://lyrics-api.binimum.org/lyrics?title=${encodeURIComponent(cleanTrack)}&artist=${encodeURIComponent(artist)}&duration=${Math.round(durationSec || 0)}`;
      const resp = await fetch(url);
      if (!resp.ok) return null;
      const data = await resp.json();
      const results = data.results;
      if (!Array.isArray(results) || results.length === 0) return null;

      // Prefer word-by-word synced TTML matches
      const best = results.find(r => r.timing_type === 'word' && r.lyricsUrl) || results[0];
      if (!best || !best.lyricsUrl) return null;

      const ttmlResp = await fetch(best.lyricsUrl);
      if (!ttmlResp.ok) return null;
      const ttmlText = await ttmlResp.text();

      // "后两者没有中文翻译/罗马音 就 去拿网易云的"
      let tlyric = null;
      let romalrc = null;
      try {
        const neteaseFallback = await searchNeteaseDirect(track, artist, durationSec);
        if (neteaseFallback) {
          tlyric = neteaseFallback.translation;
          romalrc = neteaseFallback.romaji;
        }
      } catch (err) {
        console.warn('[LyricsEngine] Failed to fetch Netease translations for TTML:', err);
      }

      const lines = parseTTML(ttmlText, tlyric, romalrc, durationSec);
      if (!lines || lines.length === 0) return null;

      return {
        source: 'apple_music_ttml',
        trackName: best.track_name || track,
        artistName: best.artist_name || artist,
        isWordSynced: true,
        lines
      };
    } catch (e) {
      console.warn('[LyricsEngine] BiniLyrics TTML search failed:', e);
      return null;
    }
  }

  // ── Provider 4: LRCLIB (Global Fallback) ───────────────────────────────────
  async function searchLrclib(track, artist, durationSec) {
    try {
      const q = `${track} ${artist}`.trim();
      const resp = await fetch(`https://lrclib.net/api/search?q=${encodeURIComponent(q)}`);
      if (!resp.ok) return null;
      const results = await resp.json();
      if (!Array.isArray(results) || results.length === 0) return null;

      const candidates = results.filter(item => {
        if (!item || skippedLyricIds.has(item.id)) return false;
        if (durationSec > 0 && item.duration) {
          return Math.abs(item.duration - durationSec) <= 6;
        }
        return true;
      });

      const best = candidates.find(c => c.syncedLyrics) || candidates[0];
      if (!best) return null;

      const lrc = best.syncedLyrics || best.plainLyrics;
      if (!lrc || !checkSimilarityWithOfficial(lrc)) return null;

      const lines = parseLrc(lrc, null, null, durationSec);
      return {
        source: 'lrclib',
        trackName: best.trackName,
        artistName: best.artistName,
        lines
      };
    } catch (e) {
      console.warn('[LyricsEngine] LRCLIB search failed:', e);
      return null;
    }
  }

  // ── Multi-Tier Priority Pipeline ──────────────────────────────────────────
  // User order: 网易云 > QQ > Musixmatch / Apple Music TTML > LRCLIB
  async function searchBestLyrics(track, artist, durationSec) {
    console.log(`[LyricsEngine Pipeline] Searching: "${track}" by "${artist}" (${durationSec}s)`);

    // Tier 1: 网易云 (Netease)
    const neteaseResult = await searchNeteaseDirect(track, artist, durationSec);
    if (neteaseResult && neteaseResult.lines && neteaseResult.lines.length > 0) {
      console.log(`[LyricsEngine Pipeline] ✅ Tier 1 Matched: Netease (${neteaseResult.lines.length} lines)`);
      return neteaseResult;
    }

    // Tier 2: QQ 音乐 (QQ)
    const qqResult = await searchQQMusic(track, artist, durationSec);
    if (qqResult && qqResult.lines && qqResult.lines.length > 0) {
      console.log(`[LyricsEngine Pipeline] ✅ Tier 2 Matched: QQ Music (${qqResult.lines.length} lines)`);
      return qqResult;
    }

    // Tier 3: Apple Music TTML (Word-by-word synced) with Netease translation fallback!
    const ttmlResult = await searchBiniLyricsTTML(track, artist, durationSec);
    if (ttmlResult && ttmlResult.lines && ttmlResult.lines.length > 0) {
      console.log(`[LyricsEngine Pipeline] ✅ Tier 3 Matched: Apple Music TTML with Syllables (${ttmlResult.lines.length} lines)`);
      return ttmlResult;
    }

    // Tier 4: LRCLIB (Fallback)
    const lrcResult = await searchLrclib(track, artist, durationSec);
    if (lrcResult && lrcResult.lines && lrcResult.lines.length > 0) {
      console.log(`[LyricsEngine Pipeline] ✅ Tier 4 Matched: LRCLIB (${lrcResult.lines.length} lines)`);
      return lrcResult;
    }

    console.log(`[LyricsEngine Pipeline] ❌ No candidate lyrics found.`);
    return null;
  }

  window.LyricsEngine = {
    cleanTrackName,
    formatLyricLine,
    parseLrc,
    parseTTML,
    detectAndInsertInstrumentals,
    searchBestLyrics,
    searchNeteaseDirect,
    searchQQMusic,
    searchBiniLyricsTTML,
    searchLrclib,
    skippedLyricIds,
    stringSimilarity,
    findIsrc,
    setOfficialReferenceLyrics
  };
})();
