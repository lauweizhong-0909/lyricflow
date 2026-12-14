const lyricsScroller = document.getElementById('lyrics-scroller');
const fixedButton = document.getElementById('fixed-btn');
const playerButton = document.getElementById('player-btn');
const settingsButton = document.getElementById('settings-btn');
const statusText = document.getElementById('status');
const hintText = document.getElementById('hint');
const lrclibBtn = document.getElementById('lrclib-btn');
const nextBtn = document.getElementById('next-btn');

// Mini player elements (P2 & P3)
const miniPlayerBtn = document.getElementById('mini-player-btn');
const miniPlayerLeft = document.getElementById('mini-player-left');
const miniTitleRow = document.getElementById('mini-title-row');
const miniArtworkCard = document.getElementById('mini-artwork-card');
const miniArtwork = document.getElementById('mini-artwork');
const miniArtworkFallback = document.getElementById('mini-artwork-fallback');
const miniArtworkOverlay = document.getElementById('mini-artwork-overlay');
const miniTitle = document.getElementById('mini-title');
const miniArtist = document.getElementById('mini-artist');
const miniProgressBox = document.getElementById('mini-progress-box');
const miniProgressFill = document.getElementById('mini-progress-fill');
const miniTimeCurr = document.getElementById('mini-time-curr');
const miniTimeDur = document.getElementById('mini-time-dur');
const miniPrevBtn = document.getElementById('mini-prev-btn');
const miniPlayBtn = document.getElementById('mini-play-btn');
const miniNextBtn = document.getElementById('mini-next-btn');
const ambientGlowEl = document.getElementById('ambient-glow');

let isFixed = false;
let isSettingsOpen = false;
let currentLines = [];
let currentActiveIndex = -1;
let songChanged = false;
let lrclibMode = false; // true = LRCLIB is active source

let displayMode = localStorage.getItem('lyrics-display-mode') || (localStorage.getItem('lyrics-mini-player') === 'true' ? 'album' : 'pure');
let isMiniPlayer = (displayMode === 'album' || displayMode === 'p5' || displayMode === 'p3r');
let isFluidTypography = localStorage.getItem('lyrics-fluid-typography') !== 'false';
let currentPlayingSec = 0;
let currentSongDurationSec = 0;
let isCurrentlyPlaying = false;
let currentSampledArtwork = '';

// P3R 3D & Audio State Variables (declared early to prevent TDZ)
var p3rAudioSplash = null;
var p3rAudioBubbles = null;
var p3rAudioMenu = null;
var p3rScene = null;
var p3rCamera = null;
var p3rRenderer = null;
var p3rMixer = null;
var p3rFallAction = null;
var p3rSwingAction = null;
var p3rAnimId = null;
var p3rModelLoaded = false;
var p3rIsRunning = false;
var p3rClock = null;

function applyStrokeStyle(style) {
  const lines = document.querySelectorAll('.lyric-line');
  lines.forEach(line => {
    line.classList.remove('light-bg', 'dark-bg');
    if (style === 'light') line.classList.add('light-bg');
    else if (style === 'dark') line.classList.add('dark-bg');
  });
  const appEl = document.getElementById('app');
  if (appEl) {
    appEl.classList.remove('light-bg', 'dark-bg');
    if (style === 'light') appEl.classList.add('light-bg');
    else if (style === 'dark') appEl.classList.add('dark-bg');
  }
  const titleRow = document.getElementById('mini-title-row');
  if (titleRow) {
    titleRow.classList.remove('light-bg', 'dark-bg');
    if (style === 'light') titleRow.classList.add('light-bg');
    else if (style === 'dark') titleRow.classList.add('dark-bg');
  }
  const progressBox = document.getElementById('mini-progress-box');
  if (progressBox) {
    progressBox.classList.remove('light-bg', 'dark-bg');
    if (style === 'light') progressBox.classList.add('light-bg');
    else if (style === 'dark') progressBox.classList.add('dark-bg');
  }
}

function updateStatus(text) {
  statusText.textContent = text || `Status: ${isFixed ? 'Locked' : 'Unlocked'}, getting lyrics...`;
}

let nextBtnTimer = null;
let lrclibBtnTimer = null;

function setLrclibBtnState(state) {
  if (lrclibBtnTimer) {
    clearTimeout(lrclibBtnTimer);
    lrclibBtnTimer = null;
  }
  // state: 'idle' | 'fetching' | 'fetching-lrclib' | 'active' | 'error'
  const neteaseIcon = lrclibBtn.querySelector('.icon-netease');
  const lrclibIcon  = lrclibBtn.querySelector('.icon-lrclib');
  const searchCount = lrclibBtn.querySelector('.search-count');

  lrclibBtn.classList.remove('active', 'fetching', 'fetching-lrclib', 'error');

  // Reset icons to default
  if (neteaseIcon) neteaseIcon.style.display = '';
  if (lrclibIcon)  lrclibIcon.style.display  = 'none';
  if (searchCount) {
    searchCount.style.display = 'none';
    searchCount.textContent = '';
  }

  if (state === 'fetching') {
    // 🔴 Searching Netease — Netease LOGO fades in and spins
    lrclibBtn.classList.add('fetching');
    lrclibBtn.title = '正在搜索网易云音乐...';
    if (searchCount) {
      searchCount.style.display = 'block'; // Show counter
    }
    lrclibBtnTimer = setTimeout(() => {
      if (lrclibBtn.classList.contains('fetching') || lrclibBtn.classList.contains('fetching-lrclib')) {
        setLrclibBtnState('error');
      }
    }, 15000);
  } else if (state === 'fetching-lrclib') {
    // 🟡 Searching LRCLIB — music note fades in and spins
    lrclibBtn.classList.add('fetching-lrclib');
    lrclibBtn.title = '正在搜索 LRCLIB...';
    if (neteaseIcon) neteaseIcon.style.display = 'none';
    if (lrclibIcon)  lrclibIcon.style.display  = 'block';
    lrclibBtnTimer = setTimeout(() => {
      if (lrclibBtn.classList.contains('fetching') || lrclibBtn.classList.contains('fetching-lrclib')) {
        setLrclibBtnState('error');
      }
    }, 15000);
  } else if (state === 'active') {
    // ✅ Found — show briefly then fade out
    lrclibBtn.classList.add('active');
    lrclibBtn.title = '歌词已同步';
    lrclibBtnTimer = setTimeout(() => {
      lrclibBtn.classList.remove('active');
    }, 2500);
  } else if (state === 'error') {
    // ❌ Not found — shake briefly then fade out
    lrclibBtn.classList.add('error');
    lrclibBtn.title = '未找到歌词';
    lrclibBtnTimer = setTimeout(() => {
      lrclibBtn.classList.remove('error');
    }, 2500);
  }
  // 'idle': no class = CSS makes it invisible (opacity:0)
}

function setNextBtnState(state) {
  if (nextBtnTimer) {
    clearTimeout(nextBtnTimer);
    nextBtnTimer = null;
  }
  nextBtn.classList.remove('active', 'fetching', 'error');
  if (state === 'fetching') {
    nextBtn.classList.add('fetching');
    nextBtn.title = '正在搜索下一候选歌词...';
    // Max 6s spinning safety timeout so user never sees it spin forever
    nextBtnTimer = setTimeout(() => {
      if (nextBtn.classList.contains('fetching')) {
        nextBtn.classList.remove('fetching');
        nextBtn.title = '歌词不准？点击跳过并获取下一个匹配';
      }
    }, 6000);
  } else if (state === 'error') {
    nextBtn.classList.add('error');
    nextBtn.title = '未找到候选歌词';
    nextBtnTimer = setTimeout(() => {
      nextBtn.classList.remove('error');
    }, 2500);
  } else if (state === 'active') {
    nextBtn.classList.add('active');
    nextBtn.title = '已切换歌词';
    nextBtnTimer = setTimeout(() => {
      nextBtn.classList.remove('active');
    }, 2500);
  } else {
    nextBtn.title = '歌词不准？点击跳过并获取下一个匹配';
  }
  updateRefreshBtnVisibility();
}

function updateRefreshBtnVisibility() {
  const hide = localStorage.getItem('lyrics-hide-refresh-btn') === 'true';
  const leftActions = document.getElementById('left-actions');
  if (leftActions) {
    leftActions.classList.toggle('hide-idle', hide);
  }
}

// ── Persona 5 Cutout Typography Engine (BoxChar / BoxText inspired) ──
function getP5CharMode(idx, total, text) {
  if (idx === 0) return 'first';
  let hash = 0;
  for (let i = 0; i < text.length; i++) {
    hash = (hash * 31 + text.charCodeAt(i)) & 0xffffffff;
  }
  const randVal = Math.abs((hash ^ (idx * 2654435761)) % 100);
  if (randVal < 22) return 'red';
  return ((idx + (randVal % 2)) % 2 === 0) ? 'white' : 'black';
}

function getP5CharTransform(idx, text) {
  let hash = 0;
  for (let i = 0; i < text.length; i++) {
    hash = (hash * 33 + text.charCodeAt(i)) & 0xffffffff;
  }
  const seed = Math.abs((hash ^ (idx * 16777619)) % 1000);
  const rot = ((seed % 110) - 55) / 10; // -5.5deg to +5.5deg
  const skew = -4 - (seed % 5);        // -4deg to -8deg
  const dy = ((seed % 50) - 25) / 10;   // -2.5px to +2.5px
  return { rot: rot.toFixed(1), skew: skew.toFixed(1), dy: dy.toFixed(1) };
}

let _s2tConverter = null;
function toTraditionalChinese(text) {
  if (!text || typeof text !== 'string') return text || '';
  try {
    if (!_s2tConverter && window.OpenCC && typeof window.OpenCC.Converter === 'function') {
      _s2tConverter = window.OpenCC.Converter({ from: 'cn', to: 'tw' });
    }
    return _s2tConverter ? _s2tConverter(text) : text;
  } catch (e) {
    return text;
  }
}

function isTraditionalModeActive() {
  const transLang = localStorage.getItem('lyrics-trans-lang') || 'zh';
  const appLang = localStorage.getItem('app-language') || 'zh';
  return transLang === 'zh-TW' || (appLang === 'zh-TW' && transLang !== 'en');
}

function isPureChineseText(text) {
  if (!text || typeof text !== 'string') return false;
  return /[\u4e00-\u9fff]/.test(text) && !/[\u3040-\u30ff\uac00-\ud7a3]/.test(text);
}

function formatLineTextToWords(text, lineObj = null) {
  if (!text) return '';
  const trimmed = text.trim();
  const useTrad = isTraditionalModeActive() && isPureChineseText(trimmed);
  const isInstrumental = (
    (lineObj && lineObj.isInstrumental) ||
    trimmed === '🎵' ||
    trimmed === '♪' ||
    /^[·.•…~—\-\s]{2,}$/.test(trimmed) ||
    /^[（\(\[\{【](?:music|instrumental|interlude|bgm|solo|guitar solo|intro|outro|间奏|间奏中|間奏|간주|演奏|伴奏|独奏|吉他独奏|小提琴独奏|钢琴独奏|纯音乐|前奏|尾奏)[）\)\]\}】]$/i.test(trimmed) ||
    /^(?:music|instrumental|interlude|bgm|solo|guitar solo|intro|outro|间奏|间奏中|间奏独白|间奏伴奏|間奏|間奏中|간주|간주중|演奏|伴奏|独奏|吉他独奏|小提琴独奏|钢琴独奏|纯音乐|前奏|尾奏)$/i.test(trimmed)
  );
  if (isInstrumental) {
    const uniqueClipId = 'note-clip-' + Math.random().toString(36).substring(2, 9);
    return `<div class="instrumental-note-box">
      <svg class="note-svg" viewBox="193 165 124 184" aria-hidden="true">
        <defs>
          <clipPath id="${uniqueClipId}">
            <rect class="note-clip-rect" x="180" y="348" width="150" height="0" />
          </clipPath>
        </defs>
        <!-- Background note (unfilled) -->
        <path class="note-path-bg" d="M 275.782 205.816 C 285.751 205.816 295.066 205.859 304.381 205.802 C 312.272 205.755 316.316 201.706 316.432 193.751 C 316.512 188.253 316.544 182.75 316.422 177.253 C 316.252 169.635 312.169 165.693 304.507 165.667 C 292.342 165.626 280.176 165.637 268.011 165.66 C 259.036 165.678 255.746 169.021 255.743 178.109 C 255.734 207.273 255.743 236.436 255.729 265.6 C 255.729 267.311 255.584 269.021 255.493 271.034 C 252.926 269.96 250.993 269 248.965 268.328 C 234.723 263.608 221.596 265.768 210.09 275.438 C 198.291 285.355 193.507 298.277 196.25 313.409 C 200.094 334.613 218.73 348.223 240.237 346.153 C 260.242 344.228 275.646 326.851 275.757 305.878 C 275.856 287.047 275.781 268.215 275.782 248.883 C 275.782 234.286 275.782 220.188 275.782 205.816 Z" />
        <!-- Foreground note (filled glowing, clipped from bottom to top) -->
        <g clip-path="url(#${uniqueClipId})">
          <path class="note-path-fill" d="M 275.782 205.816 C 285.751 205.816 295.066 205.859 304.381 205.802 C 312.272 205.755 316.316 201.706 316.432 193.751 C 316.512 188.253 316.544 182.75 316.422 177.253 C 316.252 169.635 312.169 165.693 304.507 165.667 C 292.342 165.626 280.176 165.637 268.011 165.66 C 259.036 165.678 255.746 169.021 255.743 178.109 C 255.734 207.273 255.743 236.436 255.729 265.6 C 255.729 267.311 255.584 269.021 255.493 271.034 C 252.926 269.96 250.993 269 248.965 268.328 C 234.723 263.608 221.596 265.768 210.09 275.438 C 198.291 285.355 193.507 298.277 196.25 313.409 C 200.094 334.613 218.73 348.223 240.237 346.153 C 260.242 344.228 275.646 326.851 275.757 305.878 C 275.856 287.047 275.781 268.215 275.782 248.883 C 275.782 234.286 275.782 220.188 275.782 205.816 Z" />
        </g>
      </svg>
    </div>`;
  }

  // If lineObj contains explicit word-by-word timestamps (from Apple Music TTML)
  if (lineObj && Array.isArray(lineObj.words) && lineObj.words.length > 0) {
    const totalWords = lineObj.words.length;
    let convertedWordTexts = null;
    if (useTrad) {
      const joined = lineObj.words.map(w => w.text || '').join('');
      const convertedJoined = toTraditionalChinese(joined);
      if (Array.from(convertedJoined).length === Array.from(joined).length) {
        const convChars = Array.from(convertedJoined);
        let cursor = 0;
        convertedWordTexts = lineObj.words.map(w => {
          const len = Array.from(w.text || '').length;
          const slice = convChars.slice(cursor, cursor + len).join('');
          cursor += len;
          return slice;
        });
      }
    }
    return lineObj.words.map((w, idx) => {
      const rawW = convertedWordTexts ? convertedWordTexts[idx] : (useTrad ? toTraditionalChinese(w.text) : w.text);
      const hasTrailingSpace = /\s$/.test(rawW);
      const text = rawW.trim();
      const p5Mode = getP5CharMode(idx, totalWords, text);
      const { rot, skew, dy } = getP5CharTransform(idx, text);
      return `<span class="word p5-box p5-box-${p5Mode}" data-word-idx="${idx}" data-word-start="${w.start}" data-word-end="${w.end}" data-word-state="upcoming" style="--p5-rot:${rot}deg;--p5-skew:${skew}deg;--p5-dy:${dy}px;"><span class="p5-inner">${text}</span></span>` + (hasTrailingSpace ? ' ' : '');
    }).join('');
  }
  
  // Split into CJK characters or Latin words
  const tokens = [];
  const chars = Array.from(useTrad ? toTraditionalChinese(trimmed) : trimmed);
  let curWord = '';
  
  for (let i = 0; i < chars.length; i++) {
    const ch = chars[i];
    const isCJK = /[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff\uff66-\uff9f]/.test(ch);
    if (isCJK) {
      if (curWord) {
        tokens.push(curWord);
        curWord = '';
      }
      tokens.push(ch);
    } else if (/\s/.test(ch)) {
      if (curWord) {
        tokens.push(curWord);
        curWord = '';
      }
      if (tokens.length === 0 || tokens[tokens.length - 1] !== ' ') {
        tokens.push(' ');
      }
    } else {
      curWord += ch;
    }
  }
  if (curWord) tokens.push(curWord);
  
  let wordIdx = 0;
  const nonSpaceTokens = tokens.filter(t => t !== ' ');
  const totalTokens = nonSpaceTokens.length;

  return tokens.map(token => {
    if (token === ' ') {
      return ' ';
    }
    const idx = wordIdx++;
    const p5Mode = getP5CharMode(idx, totalTokens, token);
    const { rot, skew, dy } = getP5CharTransform(idx, token);
    return `<span class="word p5-box p5-box-${p5Mode}" data-word-idx="${idx}" data-word-state="upcoming" style="--p5-rot:${rot}deg;--p5-skew:${skew}deg;--p5-dy:${dy}px;"><span class="p5-inner">${token}</span></span>`;
  }).join('');
}

let lastKnownPlaybackSec = 0;
let lastPlaybackUpdateTimestamp = performance.now();
let wordAnimationRaf = null;
let activeLineSwitchedAt = performance.now();
let lastTrackedActiveIndex = -1;

let lastProcessedWordIndex = -1;

function updateWordStates(playbackSec) {
  if (!currentLines || currentLines.length === 0 || currentActiveIndex === -1) return;
  
  // Fast-path: Only the active element needs dynamic continuous updates each frame
  const activeEl = lyricsScroller.querySelector(`.lyric-line[data-index="${currentActiveIndex}"]`);
  if (!activeEl) return;

  const line = currentLines[currentActiveIndex];
  const clipRect = activeEl.querySelector('.note-clip-rect');

  if (clipRect) {
    let progress = 0;
    const lineStart = (typeof line?.time === 'number') ? line.time : null;
    
    if (lineStart !== null && typeof playbackSec === 'number' && playbackSec >= 0) {
      let nextStart = (typeof line?.endTime === 'number' && line.endTime > lineStart) ? line.endTime : null;
      if (nextStart === null) {
        for (let k = currentActiveIndex + 1; k < currentLines.length; k++) {
          if (typeof currentLines[k]?.time === 'number' && currentLines[k].time > lineStart) {
            nextStart = currentLines[k].time;
            break;
          }
        }
      }
      const lineDur = (nextStart !== null)
        ? Math.max(0.5, nextStart - lineStart)
        : ((typeof line?.duration === 'number' && line.duration > 0) ? line.duration : 4.0);

      if (playbackSec >= lineStart) {
        progress = Math.min(1.0, Math.max(0.0, (playbackSec - lineStart) / lineDur));
      }
    } else {
      const elapsed = (performance.now() - activeLineSwitchedAt) / 1000;
      const estimatedDur = (typeof line?.duration === 'number' && line.duration > 0) ? line.duration : 4.0;
      progress = Math.min(1.0, Math.max(0.0, elapsed / estimatedDur));
    }

    const totalH = 183;
    const fillH = totalH * progress;
    const y = 348 - fillH;
    clipRect.setAttribute('y', y.toFixed(1));
    clipRect.setAttribute('height', fillH.toFixed(1));
  }

  // Dynamic per-syllable highlight for active line with timestamps:
  const activeWords = activeEl.querySelectorAll('.word[data-word-start]');
  if (activeWords.length > 0 && typeof playbackSec === 'number' && playbackSec >= 0) {
    activeWords.forEach(w => {
      const start = parseFloat(w.getAttribute('data-word-start'));
      const end = parseFloat(w.getAttribute('data-word-end'));
      if (playbackSec < start) {
        if (w.dataset.wordState !== 'upcoming') {
          w.setAttribute('data-word-state', 'upcoming');
          w.style.removeProperty('--wipe-progress');
        }
      } else if (playbackSec >= start && playbackSec <= end) {
        if (w.dataset.wordState !== 'active') {
          w.setAttribute('data-word-state', 'active');
        }
        const dur = Math.max(0.04, end - start);
        const prog = Math.min(1.0, Math.max(0.0, (playbackSec - start) / dur));
        const progStr = `${(prog * 100).toFixed(1)}%`;
        if (w._lastProg !== progStr) {
          w._lastProg = progStr;
          w.style.setProperty('--wipe-progress', progStr);
        }
      } else {
        if (w.dataset.wordState !== 'past') {
          w.setAttribute('data-word-state', 'past');
          w.style.setProperty('--wipe-progress', '100%');
        }
      }
    });
  }

  // Apple Music 绝招：下一行在开唱前平滑预热对焦（间奏结束前 1.5s，普通换句前 1.05s）
  const nextIdx = currentActiveIndex + 1;
  if (nextIdx < currentLines.length) {
    const nextLine = currentLines[nextIdx];
    const nextStart = (typeof nextLine?.time === 'number') ? nextLine.time : null;
    const nextEl = lyricsScroller.querySelector(`.lyric-line[data-index="${nextIdx}"]`);
    if (nextEl) {
      const preFocusLead = (line && line.isInstrumental) ? 1.5 : 1.05;
      if (nextStart !== null && typeof playbackSec === 'number' && (nextStart - playbackSec) <= preFocusLead && (nextStart - playbackSec) >= -0.1) {
        if (!nextEl.classList.contains('pre-focus')) nextEl.classList.add('pre-focus');
      } else {
        if (nextEl.classList.contains('pre-focus')) nextEl.classList.remove('pre-focus');
      }
    }
  }

  // Only update all line word classes when the active line actually changes
  if (lastProcessedWordIndex !== currentActiveIndex) {
    lastProcessedWordIndex = currentActiveIndex;
    const lineEls = lyricsScroller.querySelectorAll('.lyric-line');
    lineEls.forEach((el, idx) => {
      const words = el.querySelectorAll('.word');
      if (idx === currentActiveIndex) {
        if (activeWords.length === 0) {
          words.forEach(w => {
            w.setAttribute('data-word-state', 'active');
            w.style.setProperty('--wipe-progress', '100%');
          });
        }
      } else if (idx < currentActiveIndex) {
        words.forEach(w => {
          w.setAttribute('data-word-state', 'past');
          w.style.setProperty('--wipe-progress', '100%');
        });
      } else {
        words.forEach(w => {
          w.setAttribute('data-word-state', 'upcoming');
          w.style.removeProperty('--wipe-progress');
        });
      }
    });
  }
}

function renderActiveLineClasses() {
  const currentTheme = lyricsScroller.dataset.currentTheme || 'light';
  const savedStroke = localStorage.getItem('lyrics-stroke-style') || 'auto';
  const effectiveTheme = savedStroke !== 'auto' ? savedStroke : currentTheme;

  const lineEls = lyricsScroller.querySelectorAll('.lyric-line');
  const baseFontSize = getEffectiveLyricFontSize();
  const activeFontSize = `${Math.round(baseFontSize * 1.25)}px`;
  const normalFontSize = `${Math.round(baseFontSize * 0.88)}px`;

  lineEls.forEach((el, idx) => {
    const relIndex = idx - currentActiveIndex;
    const absIndex = Math.abs(relIndex);
    el.style.setProperty('--rel-index', relIndex);
    el.style.setProperty('--abs-index', absIndex);
    el.setAttribute('data-rel', relIndex);
    
    if (idx === currentActiveIndex) {
      if (!el.classList.contains('active')) {
        el.classList.remove('past', 'future', 'pre-focus');
        el.classList.add('active');
      }
    } else if (idx < currentActiveIndex) {
      if (!el.classList.contains('past')) {
        el.classList.remove('active', 'future', 'pre-focus');
        el.classList.add('past');
      }
    } else {
      if (!el.classList.contains('future')) {
        el.classList.remove('active', 'past');
        el.classList.add('future');
      }
    }
    
    // Ensure line preserves current background theme
    if (!el.classList.contains('light-bg') && !el.classList.contains('dark-bg')) {
      el.classList.add(`${effectiveTheme}-bg`);
    }

    // Apply font size: Active singing line prominently enlarged (1.25x), inactive lines subordinate
    const targetFontSize = (idx === currentActiveIndex) ? activeFontSize : normalFontSize;
    if (el.style.fontSize !== targetFontSize) {
      el.style.fontSize = targetFontSize;
    }
  });
}

function startWordAnimationLoop() {
  if (wordAnimationRaf) return;
  function tick() {
    const elapsed = isCurrentlyPlaying ? ((performance.now() - lastPlaybackUpdateTimestamp) / 1000) : 0;
    const estimatedSec = Math.max(0, lastKnownPlaybackSec + (isCurrentlyPlaying ? Math.min(elapsed, 5.0) : 0));
    
    // Smoothly progress currentActiveIndex in real-time when lines have timestamps
    const hasNumericTimes = Array.isArray(currentLines) && currentLines.length > 0 && typeof currentLines[0]?.time === 'number';
    if (hasNumericTimes && estimatedSec >= 0) {
      let matchedIdx = -1;
      const startI = (currentActiveIndex >= 0 && currentActiveIndex < currentLines.length && currentLines[currentActiveIndex]?.time <= estimatedSec)
        ? currentActiveIndex
        : 0;
      for (let i = startI; i < currentLines.length; i++) {
        if (typeof currentLines[i].time === 'number') {
          if (currentLines[i].time <= estimatedSec) {
            matchedIdx = i;
          } else {
            break;
          }
        }
      }
      if (matchedIdx !== currentActiveIndex) {
        currentActiveIndex = matchedIdx;
        renderActiveLineClasses();
        adjustScroll();
        if (typeof broadcastShareState === 'function') broadcastShareState(false);
      }
    }

    updateWordStates(estimatedSec);
    if (isCurrentlyPlaying && Array.isArray(currentLines) && currentLines.length > 0) {
      wordAnimationRaf = requestAnimationFrame(tick);
    } else {
      wordAnimationRaf = null;
    }
  }
  wordAnimationRaf = requestAnimationFrame(tick);
}
startWordAnimationLoop();

// ── Korean Hangul Revised Romanization (RR) Local Converter ────────
const KOREAN_CHOSEONG = ['g', 'kk', 'n', 'd', 'tt', 'r', 'm', 'b', 'pp', 's', 'ss', '', 'j', 'jj', 'ch', 'k', 't', 'p', 'h'];
const KOREAN_JUNGSEONG = ['a', 'ae', 'ya', 'yae', 'eo', 'e', 'yeo', 'ye', 'o', 'wa', 'wae', 'oe', 'yo', 'u', 'wo', 'we', 'wi', 'yu', 'eu', 'ui', 'i'];
const KOREAN_JONGSEONG = ['', 'k', 'k', 'ks', 'n', 'nj', 'nh', 't', 'l', 'lg', 'lm', 'lb', 'ls', 'lt', 'lp', 'lh', 'm', 'p', 'ps', 't', 't', 'ng', 't', 't', 'k', 't', 'p', 'h'];

const KOREAN_JONG_BEFORE_VOWEL = {
  1: 'g', 2: 'kk', 3: 'ks', 4: 'n', 5: 'nj', 6: 'nh', 7: 'd', 8: 'r',
  9: 'lg', 10: 'lm', 11: 'lb', 12: 'ls', 13: 'lt', 14: 'lp', 15: 'lh',
  16: 'm', 17: 'b', 18: 'ps', 19: 's', 20: 'ss', 21: 'ng', 22: 'j',
  23: 'ch', 24: 'k', 25: 't', 26: 'p', 27: 'h'
};

function romanizeHangulWord(word) {
  const sylls = [];
  for (let i = 0; i < word.length; i++) {
    const code = word.charCodeAt(i);
    if (code >= 0xAC00 && code <= 0xD7A3) {
      const sIdx = code - 0xAC00;
      const cho = Math.floor(sIdx / 588);
      const jung = Math.floor((sIdx % 588) / 28);
      const jong = sIdx % 28;
      sylls.push({ cho, jung, jong, char: word[i] });
    } else {
      sylls.push({ char: word[i] });
    }
  }

  let out = '';
  for (let i = 0; i < sylls.length; i++) {
    const s = sylls[i];
    if (s.cho === undefined) {
      out += s.char;
      continue;
    }
    const choStr = KOREAN_CHOSEONG[s.cho];
    const jungStr = KOREAN_JUNGSEONG[s.jung];
    let jongStr = KOREAN_JONGSEONG[s.jong];

    // Liaison: batchim before silent initial consonant (vowel start)
    if (s.jong > 0 && i + 1 < sylls.length && sylls[i + 1].cho !== undefined) {
      const nextS = sylls[i + 1];
      if (nextS.cho === 11) {
        jongStr = KOREAN_JONG_BEFORE_VOWEL[s.jong] || jongStr;
      }
    }
    out += choStr + jungStr + jongStr;
  }
  return out;
}

function romanizeKoreanText(text) {
  if (!text || typeof text !== 'string') return '';
  return text.split(' ').map(w => romanizeHangulWord(w)).join(' ');
}

function getEffectiveRomaji(line) {
  if (!line) return '';
  const text = typeof line === 'string' ? line : (line.text || '');
  const originalRomaji = (typeof line === 'object' && line.romaji) ? String(line.romaji).trim() : '';

  // Check if line contains Korean Hangul (AC00-D7A3)
  const isKorean = /[\uac00-\ud7a3]/.test(text);
  if (!isKorean) {
    // Non-Korean (e.g. Japanese Romaji): preserve directly
    return originalRomaji;
  }

  // Korean song: check user preference
  const style = localStorage.getItem('korean-romaji-style') || 'latin';
  if (style === 'chinese') {
    // User wants Chinese homophones / 空耳
    return isTraditionalModeActive() ? toTraditionalChinese(originalRomaji) : originalRomaji;
  }

  // User wants English Latin alphabet (Revised Romanization):
  // If original romaji already has Latin letters and NO Chinese characters, keep provider's Latin
  const hasHanzi = /[\u4e00-\u9fa5]/.test(originalRomaji);
  const hasLatin = /[a-zA-Z]/.test(originalRomaji);
  if (originalRomaji && hasLatin && !hasHanzi) {
    return originalRomaji;
  }

  // Otherwise (provider gave Chinese homophones or empty), compute standard Revised Romanization locally!
  return romanizeKoreanText(text);
}

// ── Multilingual Translation Engine (Chinese & English via Gemini / Google) ──
window._enTranslationCache = window._enTranslationCache || {};
let currentTranslatingSongKey = '';

function isSongRequiringTranslation(lines) {
  if (!Array.isArray(lines) || lines.length === 0) return false;
  return lines.some(l => {
    const txt = typeof l === 'string' ? l : (l?.text || '');
    return /[\u3040-\u30ff\uac00-\ud7a3\u4e00-\u9fa5]/.test(txt);
  });
}

async function translateLyricsWithGoogle(lines) {
  const inputLines = lines.map(l => (typeof l === 'string' ? l : (l?.text || '')).trim());
  if (inputLines.length === 0) return [];
  const text = inputLines.join('\n');
  const url = `https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=en&dt=t&q=${encodeURIComponent(text)}`;
  try {
    const resp = await fetch(url);
    if (!resp.ok) return null;
    const data = await resp.json();
    const fullTranslated = (data?.[0] || []).map(p => p?.[0]).filter(Boolean).join('');
    const resultLines = fullTranslated.split('\n').map(s => s.trim());
    return inputLines.map((_, i) => resultLines[i] || '');
  } catch (e) {
    console.warn('[Google Translate] Error:', e);
    return null;
  }
}

async function translateLyricsWithGemini(lines, apiKey) {
  if (!apiKey || !apiKey.trim()) return null;
  const inputLines = lines.map(l => (typeof l === 'string' ? l : (l?.text || '')).trim());
  if (inputLines.length === 0) return [];
  
  const prompt = `Translate each line of these song lyrics into natural, poetic English.
Maintain exact 1-to-1 line correspondence.
Return ONLY a valid JSON array of strings corresponding to each line in order:
["line 1", "line 2", ...]

Lyrics to translate:
${JSON.stringify(inputLines)}`;

  const models = ['gemini-3.5-flash-lite', 'gemini-3.1-flash-lite', 'gemini-2.5-flash'];
  for (const model of models) {
    try {
      const resp = await fetch(`https://generativelanguage.googleapis.com/v1beta/models/${model}:generateContent?key=${apiKey.trim()}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          contents: [{ parts: [{ text: prompt }] }],
          generationConfig: { temperature: 0.3 }
        })
      });
      if (!resp.ok) continue;
      const data = await resp.json();
      const rawText = data?.candidates?.[0]?.content?.parts?.[0]?.text;
      if (!rawText) continue;
      const cleaned = rawText.replace(/^```(?:json)?\s*/i, '').replace(/```\s*$/, '').trim();
      const parsed = JSON.parse(cleaned);
      if (Array.isArray(parsed) && parsed.length === inputLines.length) {
        return parsed;
      }
    } catch (e) {
      console.warn(`[Gemini Translate] Model ${model} error:`, e);
    }
  }
  return null;
}

async function fetchAndApplyEnglishTranslation(lines, songKey, force = false) {
  if (!lines || lines.length === 0 || !songKey) return;
  const transLang = localStorage.getItem('lyrics-trans-lang') || 'zh';
  if (transLang !== 'en') return;
  if (!isSongRequiringTranslation(lines)) return;

  const engine = localStorage.getItem('lyrics-trans-engine') || 'gemini';
  const fullCacheKey = `${songKey}_${engine}`;

  // Check in-memory & local cache
  if (!force && window._enTranslationCache[fullCacheKey]) {
    const cached = window._enTranslationCache[fullCacheKey];
    lines.forEach((l, idx) => {
      if (typeof l === 'object' && l) l.translation_en = cached[idx] || '';
    });
    return;
  }
  if (!force) {
    try {
      const stored = localStorage.getItem(fullCacheKey);
      if (stored) {
        const cached = JSON.parse(stored);
        if (Array.isArray(cached) && cached.length === lines.length) {
          window._enTranslationCache[fullCacheKey] = cached;
          lines.forEach((l, idx) => {
            if (typeof l === 'object' && l) l.translation_en = cached[idx] || '';
          });
          return;
        }
      }
    } catch (e) {}
  }

  // Prevent duplicate concurrent requests for same song & engine
  if (currentTranslatingSongKey === fullCacheKey) return;
  currentTranslatingSongKey = fullCacheKey;

  let translated = null;
  if (engine === 'gemini') {
    let apiKey = localStorage.getItem('lyrics-gemini-api-key') || '';
    if (!apiKey && window.__TAURI__?.core?.invoke) {
      try { apiKey = await window.__TAURI__.core.invoke('get_gemini_api_key'); } catch (e) {}
    }
    if (apiKey) {
      translated = await translateLyricsWithGemini(lines, apiKey);
    }
    // Fallback to Google Translate if Gemini fails or no key
    if (!translated) {
      translated = await translateLyricsWithGoogle(lines);
    }
  } else {
    translated = await translateLyricsWithGoogle(lines);
  }

  currentTranslatingSongKey = '';

  if (Array.isArray(translated) && translated.length === lines.length) {
    window._enTranslationCache[fullCacheKey] = translated;
    try {
      localStorage.setItem(fullCacheKey, JSON.stringify(translated));
    } catch (e) {}

    // Apply to current lines and trigger immediate re-render
    lines.forEach((l, idx) => {
      if (typeof l === 'object' && l) l.translation_en = translated[idx] || '';
    });
    songChanged = true;
    if (typeof renderLyrics === 'function') renderLyrics();
    if (typeof broadcastShareState === 'function') broadcastShareState(true);
  }
}

function renderLyrics() {
  if (!currentLines || currentLines.length === 0) {
    lyricsScroller.innerHTML = '';
    lyricsScroller.style.transform = 'translateY(0px)';
    currentActiveIndex = -1;
    lastTrackedActiveIndex = -1;
    return;
  }

  // Detect active line change to reset cascading delay
  if (currentActiveIndex !== lastTrackedActiveIndex) {
    lastTrackedActiveIndex = currentActiveIndex;
    activeLineSwitchedAt = performance.now();
  }

  // 1. Re-render the full DOM list ONLY if the song changed or lines are different
  if (songChanged) {
    let html = '';
    const showTranslation = localStorage.getItem('show-translation') !== 'false';
    currentLines.forEach((line, idx) => {
      const text = (typeof line === 'string' ? line : (line?.text || '')).trim();
      const isInst = (
        (line && line.isInstrumental) ||
        text === '♪' ||
        text === '🎵' ||
        /^[·.•…~—\-\s]{2,}$/.test(text) ||
        /^[（\(\[\{【](?:music|instrumental|interlude|bgm|solo|guitar solo|intro|outro|间奏|间奏中|間奏|간주|演奏|伴奏|独奏|吉他独奏|小提琴独奏|钢琴独奏|纯音乐|前奏|尾奏)[）\)\]\}】]$/i.test(text) ||
        /^(?:music|instrumental|interlude|bgm|solo|guitar solo|intro|outro|间奏|间奏中|间奏独白|间奏伴奏|間奏|间奏中|間奏|간주|간주중|演奏|伴奏|独奏|吉他独奏|小提琴独奏|钢琴独奏|纯音乐|前奏|尾奏)$/i.test(text)
      );
      if (isInst) {
        if (line && typeof line === 'object') line.isInstrumental = true;
        const textFormatted = formatLineTextToWords('♪', line);
        html += `<div class="lyric-line instrumental-line" data-index="${idx}"><div class="lyric-primary">${textFormatted}</div></div>`;
      } else if (typeof line === 'string') {
        const textFormatted = formatLineTextToWords(line, null);
        html += `<div class="lyric-line" data-index="${idx}"><div class="lyric-primary">${textFormatted}</div></div>`;
      } else {
        const textFormatted = formatLineTextToWords(line.text, line);
        let lineHtml = `<div class="lyric-primary">${textFormatted}</div>`;
        if (showTranslation) {
          const effectiveRomaji = getEffectiveRomaji(line);
          if (effectiveRomaji) {
            lineHtml += `<div class="lyric-secondary romaji-text">${effectiveRomaji}</div>`;
          }
          const transLang = localStorage.getItem('lyrics-trans-lang') || 'zh';
          let effectiveTrans = (transLang === 'en' && line.translation_en) ? line.translation_en : line.translation;
          if (effectiveTrans && effectiveTrans.trim()) {
            let outTrans = effectiveTrans.trim();
            if (transLang !== 'en' && isTraditionalModeActive()) {
              outTrans = toTraditionalChinese(outTrans);
            }
            lineHtml += `<div class="lyric-secondary translation-text">${outTrans}</div>`;
          }
        }
        html += `<div class="lyric-line" data-index="${idx}">${lineHtml}</div>`;
      }
    });
    lyricsScroller.innerHTML = html;
    songChanged = false;
    updateFluidTypography();
    // Apply current stroke style classes to new elements immediately
    const savedStroke = localStorage.getItem('lyrics-stroke-style') || 'auto';
    if (savedStroke !== 'auto') {
      applyStrokeStyle(savedStroke);
    } else {
      const currentTheme = lyricsScroller.dataset.currentTheme || 'light';
      applyStrokeStyle(currentTheme);
      if (window.electronAPI && window.electronAPI.triggerAutoTheme) {
        window.electronAPI.triggerAutoTheme();
      }
    }
  }

  // 2. Update classes on existing elements WITHOUT cancelling running animations
  renderActiveLineClasses();

  // 3. Update word highlight progress
  updateWordStates(lastKnownPlaybackSec);

  // 4. Smoothly center the active line vertically
  adjustScroll();
}

function adjustScroll() {
  const container = document.getElementById('lyrics-container');
  if (!container || currentActiveIndex === -1) return;

  const containerHeight = container.clientHeight || 120;
  const activeEl = lyricsScroller.querySelector(`.lyric-line[data-index="${currentActiveIndex}"]`);
  
  if (activeEl) {
    const elOffsetTop = activeEl.offsetTop;
    const elHeight = activeEl.offsetHeight || 38;
    
    // Apple Music optical vertical centering (active line sits comfortably at optical focus)
    const targetY = (containerHeight * 0.48) - (elHeight / 2) - elOffsetTop;
    
    lyricsScroller.style.transform = `translate3d(0, ${Math.round(targetY)}px, 0)`;
  }
}

// Re-adjust scrolling on window resize
window.addEventListener('resize', adjustScroll);

function updateFixedUI(enabled) {
  isFixed = enabled;
  
  if (miniPlayerBtn) miniPlayerBtn.classList.toggle('hidden', isFixed);
  settingsButton.classList.toggle('hidden', isFixed);
  fixedButton.classList.toggle('hidden', isFixed);
  if (playerButton) playerButton.classList.toggle('hidden', isFixed);
  const ramBtnEl = document.getElementById('ram-btn');
  if (ramBtnEl) ramBtnEl.classList.toggle('hidden', isFixed);
  const fsBtnEl = document.getElementById('fullscreen-btn');
  if (fsBtnEl) fsBtnEl.classList.toggle('hidden', isFixed);
  const shareBtnEl = document.getElementById('share-btn');
  if (shareBtnEl) shareBtnEl.classList.toggle('hidden', isFixed);
  
  // Hide/show top bar when locked
  const topBar = document.getElementById('top-bar');
  if (topBar) {
    topBar.style.display = isFixed ? 'none' : 'flex';
  }
  
  if (isFixed) {
    if (controlsIdleTimer) {
      clearTimeout(controlsIdleTimer);
      controlsIdleTimer = null;
    }
    document.body.classList.remove('controls-idle');
    document.body.classList.remove('unlocked');
    hintText.classList.remove('hidden');
    updateStatus('Status: Locked (click-through mode enabled)');
    setTimeout(() => hintText.classList.add('hidden'), 4000);
  } else {
    document.body.classList.add('unlocked');
    document.body.classList.remove('cursor-not-interactive');
    document.body.classList.add('interactive-active');
    hintText.classList.add('hidden');
    updateStatus('Status: Unlocked. Adjust settings below');
    showTopControls();
  }
  
  // Recalculate scrolling center since container height changes when topbar toggles
  setTimeout(() => {
    adjustScroll();
    updateInteractiveRects();
  }, 100);
}

// ── Top Controls Auto-Hide (7s idle or mouse outside container) ──
let controlsIdleTimer = null;

function hideTopControls() {
  if (!isFixed) {
    document.body.classList.add('controls-idle');
  }
}

function showTopControls() {
  document.body.classList.remove('controls-idle');
  resetControlsIdleTimer();
}

function resetControlsIdleTimer() {
  if (controlsIdleTimer) {
    clearTimeout(controlsIdleTimer);
    controlsIdleTimer = null;
  }
  if (!isFixed) {
    controlsIdleTimer = setTimeout(() => {
      hideTopControls();
    }, 7000);
  }
}

const appContainer = document.getElementById('app') || document.body;
window.addEventListener('mousemove', showTopControls, true);
window.addEventListener('mouseenter', showTopControls, true);
window.addEventListener('focus', showTopControls);
appContainer.addEventListener('mousemove', showTopControls, true);
appContainer.addEventListener('mouseenter', showTopControls, true);
appContainer.addEventListener('mouseleave', (e) => {
  if (!isFixed && !e.relatedTarget) {
    hideTopControls();
  }
});

function setFixedMode(enabled) {
  window.electronAPI.setClickThrough(enabled).then(() => {
    updateFixedUI(enabled);
  });
}

// Keep UI strictly in sync when lock state changes from shortcuts (Ctrl+Alt+U) or tray
window.electronAPI.onLockStateChanged((_, enabled) => {
  if (typeof enabled === 'boolean') {
    updateFixedUI(enabled);
  }
});

function toggleSettings() {
  if (window.electronAPI && window.electronAPI.openSettingsWindow) {
    window.electronAPI.openSettingsWindow();
  }
}

// ── Drag region listener: guarantee window dragging even after Win+D restore ──
const appEl = document.getElementById('app');
if (appEl) {
  appEl.addEventListener('mousedown', (e) => {
    if (e.button === 0 && !isFixed) {
      if (e.target.closest('button, input, select, textarea, .top-controls, #left-actions, .color-picker-wrapper, .mini-ctrl-btn, #mini-progress-box, .lyric-line, a, [data-no-drag]')) {
        return;
      }
      if (window.electronAPI && window.electronAPI.startDragging) {
        window.electronAPI.startDragging();
      }
    }
  });
}

// ── Mini Player and Action button Interactivity ──
function formatTime(sec) {
  if (isNaN(sec) || sec < 0) return '0:00';
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${s < 10 ? '0' : ''}${s}`;
}

function updateInteractiveRects() {
  if (!window.electronAPI || !window.electronAPI.setInteractiveRects) return;
  const rects = [];

  const shareModal = document.getElementById('share-modal');
  if (shareModal && !shareModal.classList.contains('hidden')) {
    const card = shareModal.querySelector('.share-modal-card') || shareModal;
    const r = card.getBoundingClientRect();
    if (r.width > 0 && r.height > 0) {
      rects.push({
        x: Math.floor(r.left),
        y: Math.floor(r.top),
        width: Math.ceil(r.width),
        height: Math.ceil(r.height)
      });
    }
    window.electronAPI.setInteractiveRects(rects);
    return;
  }

  if (isMiniPlayer) {
    const miniLeft = document.getElementById('mini-player-left');
    if (miniLeft && !miniLeft.classList.contains('hidden')) {
      const r = miniLeft.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        rects.push({
          x: Math.floor(r.left - 8),
          y: Math.floor(r.top - 8),
          width: Math.ceil(r.width + 16),
          height: Math.ceil(r.height + 16)
        });
      }
    }
    const artworkCard = document.getElementById('mini-artwork-card');
    if (artworkCard) {
      const r = artworkCard.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        rects.push({
          x: Math.floor(r.left),
          y: Math.floor(r.top),
          width: Math.ceil(r.width),
          height: Math.ceil(r.height)
        });
      }
    }
    const progressBox = document.getElementById('mini-progress-box');
    if (progressBox) {
      const r = progressBox.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        rects.push({
          x: Math.floor(r.left - 6),
          y: Math.floor(r.top - 6),
          width: Math.ceil(r.width + 12),
          height: Math.ceil(r.height + 14)
        });
      }
    }
  }

  window.electronAPI.setInteractiveRects(rects);
}

window.addEventListener('resize', () => {
  adjustScroll();
  updateInteractiveRects();
});

function setDisplayMode(mode, showNotice = true) {
  if (!['pure', 'album', 'p5', 'p3r'].includes(mode)) {
    mode = 'pure';
  }
  displayMode = mode;
  localStorage.setItem('lyrics-display-mode', mode);
  
  const hasMini = (mode === 'album' || mode === 'p5' || mode === 'p3r');
  isMiniPlayer = hasMini;
  localStorage.setItem('lyrics-mini-player', hasMini ? 'true' : 'false');

  const appEl = document.getElementById('app');
  if (appEl) {
    appEl.classList.toggle('mini-player-active', hasMini);
    appEl.classList.toggle('theme-p5', mode === 'p5');
    appEl.classList.toggle('theme-p3r', mode === 'p3r');
  }
  document.body.classList.toggle('theme-p5', mode === 'p5');
  document.body.classList.toggle('theme-p3r', mode === 'p3r');

  const miniLeft = document.getElementById('mini-player-left');
  if (miniLeft) miniLeft.classList.toggle('hidden', !hasMini);
  const titleRow = document.getElementById('mini-title-row');
  if (titleRow) titleRow.classList.toggle('hidden', !hasMini);

  // Update playback controls placement:
  // Controls stay consistently inside album cover (#mini-artwork-overlay) on hover across all mini-player modes
  const artworkOverlay = document.getElementById('mini-artwork-overlay');
  if (miniPrevBtn && miniPlayBtn && miniNextBtn && artworkOverlay) {
    if (miniPlayBtn.parentElement !== artworkOverlay) {
      artworkOverlay.appendChild(miniPrevBtn);
      artworkOverlay.appendChild(miniPlayBtn);
      artworkOverlay.appendChild(miniNextBtn);
    }
  }

  // Update button tooltip
  const modeBtn = document.getElementById('mini-player-btn');
  if (modeBtn) {
    if (mode === 'pure') {
      modeBtn.title = '当前: 纯净歌词模式 (Ctrl+Alt+P 切换)';
    } else if (mode === 'album') {
      modeBtn.title = '当前: 专辑播放器模式 (Ctrl+Alt+P 切换)';
    } else if (mode === 'p5') {
      modeBtn.title = '当前: Persona 5 专属风格 (Ctrl+Alt+P 切换)';
    } else if (mode === 'p3r') {
      modeBtn.title = '当前: Persona 3 Reload 专属风格 (Ctrl+Alt+P 切换)';
    }
  }

  // Handle 3D P3R animation and sounds
  if (mode === 'p3r') {
    if (typeof initOrPlayP3R === 'function') initOrPlayP3R();
  } else {
    if (typeof stopP3R === 'function') stopP3R();
  }

  if (showNotice) {
    if (mode === 'pure') {
      showToast('🪟 已切换为：纯净歌词模式');
    } else if (mode === 'album') {
      showToast('🎵 已切换为：专辑播放器模式');
    } else if (mode === 'p5') {
      showToast('🃏 已开启：Persona 5 专属风格 (Take Your Time)');
    } else if (mode === 'p3r') {
      showToast('🌊 已开启：Persona 3 Reload 专属风格 (Full Moon Protocol)');
    }
  }

  // Re-render lyrics to ensure P5 BoxChar sticker or P3R attributes are generated
  songChanged = true;
  if (typeof renderLyrics === 'function') {
    renderLyrics();
  }

  updateFluidTypography();

  setTimeout(() => {
    updateFluidTypography();
    adjustScroll();
    updateInteractiveRects();
  }, 100);
}

const ALL_DISPLAY_MODES = ['pure', 'album', 'p5', 'p3r'];

function getEnabledDisplayModes() {
  try {
    const raw = localStorage.getItem('lyrics-enabled-themes');
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        const valid = ALL_DISPLAY_MODES.filter(m => parsed.includes(m));
        if (valid.length > 0) return valid;
      }
    }
  } catch (e) {}
  return [...ALL_DISPLAY_MODES];
}

function cycleDisplayMode() {
  const modes = getEnabledDisplayModes();
  if (modes.length === 1) {
    if (displayMode !== modes[0]) {
      setDisplayMode(modes[0], true);
    }
    return;
  }
  const curIdx = modes.indexOf(displayMode);
  const nextMode = modes[(curIdx + 1) % modes.length];
  setDisplayMode(nextMode, true);
}

function setMiniPlayerMode(enabled) {
  if (enabled) {
    setDisplayMode(displayMode === 'p5' ? 'p5' : 'album');
  } else {
    setDisplayMode('pure');
  }
}

// ── P3/P4: Hover Interaction on Album Artwork ──
if (miniArtworkCard) {
  miniArtworkCard.addEventListener('mouseenter', () => {
    miniArtworkCard.classList.add('hover-active');
  });
  miniArtworkCard.addEventListener('mouseleave', () => {
    miniArtworkCard.classList.remove('hover-active');
    if (document.activeElement && document.activeElement.blur) {
      document.activeElement.blur();
    }
  });
}

// Guarantee buttons lose focus immediately after interaction
[miniPlayBtn, miniPrevBtn, miniNextBtn].forEach(btn => {
  if (btn) {
    btn.addEventListener('mouseup', () => btn.blur());
    btn.addEventListener('mouseleave', () => btn.blur());
  }
});

if (window.electronAPI && window.electronAPI.onCursorInteractiveChanged) {
  window.electronAPI.onCursorInteractiveChanged((_, isInteractive) => {
    document.body.classList.toggle('interactive-active', isInteractive);
    document.body.classList.toggle('cursor-not-interactive', !isInteractive);
    if (!isInteractive) {
      if (miniArtworkCard) miniArtworkCard.classList.remove('hover-active');
      if (document.activeElement && document.activeElement.blur) {
        document.activeElement.blur();
      }
      // Clear Chromium internal element hover state
      window.dispatchEvent(new MouseEvent('mousemove', { clientX: -9999, clientY: -9999 }));
    }
  });
}

// ── Mini Player Controls Listeners (P3) ──
if (miniPlayBtn) {
  miniPlayBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    miniPlayBtn.blur();
    playP3RMenuSound();
    if (window.electronAPI && window.electronAPI.mediaControl) {
      window.electronAPI.mediaControl('play_pause');
    }
  });
}

if (miniPrevBtn) {
  miniPrevBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    miniPrevBtn.blur();
    playP3RMenuSound();
    if (window.electronAPI && window.electronAPI.mediaControl) {
      window.electronAPI.mediaControl('prev');
    }
  });
}

if (miniNextBtn) {
  miniNextBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    miniNextBtn.blur();
    playP3RMenuSound();
    if (window.electronAPI && window.electronAPI.mediaControl) {
      window.electronAPI.mediaControl('next');
    }
  });
}

// ── P2: Smooth Progress Bar Click & Scrubbing ──
if (miniProgressBox) {
  let isDraggingProgress = false;

  function handleProgressSeek(e) {
    if (currentSongDurationSec > 0 && window.electronAPI && window.electronAPI.mediaControl) {
      const rect = miniProgressBox.getBoundingClientRect();
      const pct = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
      const targetSec = pct * currentSongDurationSec;
      if (miniProgressFill) miniProgressFill.style.width = `${pct * 100}%`;
      if (miniTimeCurr) miniTimeCurr.textContent = formatTime(targetSec);
      window.electronAPI.mediaControl('seek', targetSec);
    }
  }

  miniProgressBox.addEventListener('click', (e) => {
    e.stopPropagation();
    handleProgressSeek(e);
  });

  miniProgressBox.addEventListener('mousedown', (e) => {
    e.stopPropagation();
    isDraggingProgress = true;
    handleProgressSeek(e);
  });

  window.addEventListener('mousemove', (e) => {
    if (isDraggingProgress) {
      handleProgressSeek(e);
    }
  });

  window.addEventListener('mouseup', () => {
    isDraggingProgress = false;
  });
}

if (miniPlayerBtn) {
  miniPlayerBtn.addEventListener('click', () => {
    cycleDisplayMode();
  });
}

if (window.electronAPI && window.electronAPI.onToggleMiniPlayer) {
  window.electronAPI.onToggleMiniPlayer(() => {
    cycleDisplayMode();
  });
}

// ── Fluid Typography & Dynamic Font Size Function ──
function getEffectiveLyricFontSize() {
  const baseSize = parseInt(localStorage.getItem('lyrics-font-size') || '24', 10);
  if (isFullscreen) {
    // 全屏模式下字号显著增大：基础字号 + 18px，在大屏上保持至少 48px，确保清晰醒目
    return Math.max(48, baseSize + 18);
  }
  let size = baseSize;
  if (isFluidTypography) {
    const w = window.innerWidth;
    const h = window.innerHeight;
    const scale = Math.max(0.65, Math.min(1.35, Math.sqrt((w * h) / (645 * 171))));
    size = Math.round(baseSize * scale);
  }
  // P5 风格下，每个字是独立撕纸卡片，字号应用 0.70 缩放比，紧凑精致
  if (displayMode === 'p5') {
    size = Math.min(Math.round(size * 0.70), 20);
  } else if (displayMode === 'album' || displayMode === 'p3r') {
    size = Math.min(size, 24);
  }
  return Math.max(14, size);
}

function updateFluidTypography() {
  const targetSize = getEffectiveLyricFontSize();
  const lines = document.querySelectorAll('.lyric-line');
  lines.forEach(l => {
    l.style.fontSize = `${targetSize}px`;
    l.style.lineHeight = `${Math.round(targetSize * 1.35)}px`;
  });
  adjustScroll();
}

// ── Smooth Window Resize Background Blur & Dynamic Aperture ──
let resizeBlurTimer = null;
function handleWindowResizeBlur() {
  const p5Wall = document.getElementById('p5-wallpaper');
  if (p5Wall && !p5Wall.classList.contains('is-resizing')) {
    p5Wall.classList.add('is-resizing');
  }
  document.body.classList.add('window-resizing');

  if (resizeBlurTimer) {
    clearTimeout(resizeBlurTimer);
  }
  // 窗口拉伸/裁剪停下后，平滑丝滑渐渐变清楚 (从 blur(14px) 缓动回 blur(0px))
  resizeBlurTimer = setTimeout(() => {
    if (p5Wall) {
      p5Wall.classList.remove('is-resizing');
    }
    document.body.classList.remove('window-resizing');
  }, 280);
}

window.addEventListener('resize', () => {
  handleWindowResizeBlur();
  if (window.electronAPI && window.electronAPI.isFullscreen) {
    window.electronAPI.isFullscreen().then(isFull => {
      if (typeof isFull === 'boolean' && isFull !== isFullscreen) {
        updateFullscreenUI(isFull);
      }
    });
  }
  updateFluidTypography();
  adjustScroll();
  updateInteractiveRects();
  restartTitleMarquee();
});

// ── Ambient Glow Extractor ──
function updateAmbientGlowFromImage(imgUrl) {
  if (!imgUrl || imgUrl === currentSampledArtwork) return;
  currentSampledArtwork = imgUrl;

  const img = new Image();
  img.crossOrigin = 'Anonymous';
  img.onload = () => {
    try {
      const canvas = document.getElementById('color-extractor-canvas') || document.createElement('canvas');
      canvas.width = 32;
      canvas.height = 32;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(img, 0, 0, 32, 32);
      const data = ctx.getImageData(0, 0, 32, 32).data;

      let rSum1 = 0, gSum1 = 0, bSum1 = 0, count1 = 0;
      let rSum2 = 0, gSum2 = 0, bSum2 = 0, count2 = 0;

      for (let i = 0; i < data.length; i += 16) {
        const r = data[i], g = data[i + 1], b = data[i + 2];
        const max = Math.max(r, g, b), min = Math.min(r, g, b);
        const sat = max === 0 ? 0 : (max - min) / max;
        const lum = 0.299 * r + 0.587 * g + 0.114 * b;

        if (lum > 25 && lum < 235 && sat > 0.15) {
          if (r > b) {
            rSum1 += r; gSum1 += g; bSum1 += b; count1++;
          } else {
            rSum2 += r; gSum2 += g; bSum2 += b; count2++;
          }
        }
      }

      if (count1 > 0) {
        const c1 = `rgba(${Math.round(rSum1/count1)}, ${Math.round(gSum1/count1)}, ${Math.round(bSum1/count1)}, 0.55)`;
        document.documentElement.style.setProperty('--ambient-color-1', c1);
      }
      if (count2 > 0) {
        const c2 = `rgba(${Math.round(rSum2/count2)}, ${Math.round(gSum2/count2)}, ${Math.round(bSum2/count2)}, 0.45)`;
        document.documentElement.style.setProperty('--ambient-color-2', c2);
      }
    } catch(e) {
      console.warn('[AmbientGlow] Canvas extract notice:', e);
    }
  };
  img.src = imgUrl;
}

lrclibBtn.addEventListener('click', () => {
  if (lrclibMode) {
    lrclibMode = false;
    setLrclibBtnState('idle');
    window.electronAPI.requestLrclib(); // tells main to disable lrclib override
    updateStatus('Status: Switched back to YouTube Music lyrics');
  } else {
    setLrclibBtnState('fetching');
    window.electronAPI.requestLrclib();
    updateStatus('Status: Fetching LRCLIB synced lyrics...');
  }
});

nextBtn.addEventListener('click', () => {
  setNextBtnState('fetching');
  updateStatus('Status: Skipping current match and fetching next...');
  window.electronAPI.requestNextLyrics();
});

window.electronAPI.onTriggerRefreshShortcut(() => {
  setNextBtnState('fetching');
  showToast('🟣 Ctrl+Alt+T: 正在通过 AI / 智能规则匹配候选歌词...');
});

window.electronAPI.onTriggerRefreshLrclib(() => {
  setLrclibBtnState('fetching-lrclib');
  showToast('🎵 Ctrl+Alt+R: 正在搜索 LRCLIB 歌词...');
  window.electronAPI.requestNextLyricsForce('lrclib');
});

window.electronAPI.onTriggerRefreshNetease(() => {
  setLrclibBtnState('fetching');
  showToast('🔴 Ctrl+Alt+Y: 正在搜索网易云歌词...');
  window.electronAPI.requestNextLyricsForce('netease');
});

window.electronAPI.onNeteaseRetryProgress((_, data) => {
  const searchCount = lrclibBtn.querySelector('.search-count');
  if (searchCount) {
    searchCount.textContent = `${data.attempt}/${data.total}`;
  }
});

window.electronAPI.onLrclibStatus((_, data) => {
  if (data.status === 'fetching') {
    // 🔴 Netease search started
    lrclibMode = false;
    setLrclibBtnState('fetching');
  } else if (data.status === 'fetching-lrclib') {
    // 🟡 Netease failed, now trying LRCLIB
    lrclibMode = false;
    setLrclibBtnState('fetching-lrclib');
  } else if (data.status === 'active') {
    lrclibMode = data.source === 'netease' ? false : true;
    setLrclibBtnState('active');
    setNextBtnState('active');
    updateStatus(`Status: 歌词已同步 — ${data.lines || 0} 行`);
  } else if (data.status === 'plain') {
    lrclibMode = data.source === 'netease' ? false : true;
    setLrclibBtnState('active');
    setNextBtnState('active');
    updateStatus(`Status: 平铺歌词 (渐进同步)`);
  } else if (data.status === 'not_found') {
    lrclibMode = false;
    setLrclibBtnState('error');
    setNextBtnState('error');
    updateStatus('Status: 未找到歌词，使用 YouTube Music');
  } else if (data.status === 'reset') {
    lrclibMode = false;
    setLrclibBtnState('idle');
    setNextBtnState('idle');
  } else if (data.status === 'disabled') {
    lrclibMode = false;
    setLrclibBtnState('idle');
    setNextBtnState('idle');
  } else if (data.status === 'error') {
    lrclibMode = false;
    setLrclibBtnState('error');
    setNextBtnState('error');
  }
});

window.electronAPI.onAiSyncStatus((_, data) => {
  if (data.status === 'error') {
    setNextBtnState('error');
    updateStatus(`Status: AI: ${data.message}`);
    showToast(`⚠️ ${data.message}`);
  } else if (data.status === 'active') {
    setNextBtnState('active');
    updateStatus(`Status: ${data.message || '歌词已同步'}`);
    showToast(`✅ ${data.message || '歌词已同步'}`);
  } else if (data.status === 'progress') {
    updateStatus(`Status: ${data.message}`);
    if (data.message && data.message.includes('⚠️')) {
      showToast(data.message);
    }
  }
});

fixedButton.addEventListener('click', () => {
  setFixedMode(true);
});

if (playerButton) {
  playerButton.addEventListener('click', () => {
    if (window.electronAPI && window.electronAPI.togglePlayer) {
      window.electronAPI.togglePlayer();
    }
  });
}

const offsetMinusBtn = document.getElementById('offset-minus-btn');
const offsetPlusBtn  = document.getElementById('offset-plus-btn');
const ramBtn         = document.getElementById('ram-btn');

if (offsetMinusBtn) {
  offsetMinusBtn.addEventListener('click', () => {
    if (window.electronAPI && window.electronAPI.adjustLyricsOffset) {
      window.electronAPI.adjustLyricsOffset(-500);
    }
  });
}

if (offsetPlusBtn) {
  offsetPlusBtn.addEventListener('click', () => {
    if (window.electronAPI && window.electronAPI.adjustLyricsOffset) {
      window.electronAPI.adjustLyricsOffset(500);
    }
  });
}

if (ramBtn) {
  ramBtn.addEventListener('click', () => {
    if (window.electronAPI && window.electronAPI.compressRam) {
      window.electronAPI.compressRam();
      showToast('⚡ 物理内存已成功强制压缩优化');
    }
  });
}

const fullscreenBtn = document.getElementById('fullscreen-btn');
let isFullscreen = false;

// ── Song Title Ticker Marquee (单向无缝向左循环滚动，头部原本状态停顿 2.8 秒) ──
let currentTrackTitle = '';
let titleMarqueeTimer = null;
let marqueeCycleId = 0;

function setMiniPlayerTitle(title) {
  if (!miniTitle) return;
  const cleanTitle = (title || '未在播放').trim();
  if (cleanTitle === currentTrackTitle && miniTitle.querySelector('.mini-title-track')) return;
  currentTrackTitle = cleanTitle;
  miniTitle.title = cleanTitle;

  miniTitle.innerHTML = `
    <div id="mini-title-track" class="mini-title-track">
      <span class="mini-title-seg" id="mini-title-seg1"></span>
      <span class="mini-title-spacer" id="mini-title-gap"></span>
      <span class="mini-title-seg" id="mini-title-seg2"></span>
    </div>
  `;
  const seg1 = document.getElementById('mini-title-seg1');
  const seg2 = document.getElementById('mini-title-seg2');
  if (seg1) seg1.textContent = cleanTitle;
  if (seg2) seg2.textContent = cleanTitle;

  restartTitleMarquee();
}

function restartTitleMarquee() {
  if (titleMarqueeTimer) {
    clearTimeout(titleMarqueeTimer);
    titleMarqueeTimer = null;
  }
  marqueeCycleId++;
  const thisCycle = marqueeCycleId;

  const track = document.getElementById('mini-title-track');
  const seg1 = document.getElementById('mini-title-seg1');
  const gap = document.getElementById('mini-title-gap');
  const seg2 = document.getElementById('mini-title-seg2');
  if (!track || !seg1 || !miniTitle) return;

  track.style.transition = 'none';
  track.style.transform = 'translateX(0px)';

  setTimeout(() => {
    if (thisCycle !== marqueeCycleId) return;

    const containerWidth = miniTitle.clientWidth;
    const itemWidth = seg1.getBoundingClientRect().width;

    // 够格的歌名（未超出容器可视宽度）绝对不要移动
    if (itemWidth <= containerWidth + 2) {
      if (gap) gap.style.display = 'none';
      if (seg2) seg2.style.display = 'none';
      miniTitle.style.justifyContent = (isFullscreen && displayMode !== 'p3r') ? 'center' : 'flex-start';
      track.style.transform = 'translateX(0px)';
      return;
    }

    // 不够格的歌名（超出容器）：显示尾部空格和第二段，左对齐，单向无缝左移
    if (gap) gap.style.display = 'inline-block';
    if (seg2) seg2.style.display = 'inline-block';
    miniTitle.style.justifyContent = 'flex-start';

    const gapWidth = gap ? gap.getBoundingClientRect().width : 38;
    const totalShift = Math.round(itemWidth + gapWidth);
    const speed = 25; // 像素/秒，匀速平滑
    const scrollDuration = totalShift / speed;

    function runStep() {
      if (thisCycle !== marqueeCycleId) return;

      // 1. 头到最左边原本的状态下，停顿 2.8 秒
      track.style.transition = 'none';
      track.style.transform = 'translateX(0px)';

      titleMarqueeTimer = setTimeout(() => {
        if (thisCycle !== marqueeCycleId) return;

        // 2. 匀速只向左移动（不反向回滚）
        track.style.transition = `transform ${scrollDuration}s linear`;
        track.style.transform = `translateX(-${totalShift}px)`;

        // 3. 当尾部衔接的歌名头部完整到达最左边位置时瞬间重置为0（视觉完全无缝衔接），停顿并循环
        titleMarqueeTimer = setTimeout(() => {
          if (thisCycle !== marqueeCycleId) return;
          runStep();
        }, scrollDuration * 1000);
      }, 2800);
    }

    runStep();
  }, 100);
}

function updateFullscreenUI(isFull) {
  isFullscreen = Boolean(isFull);
  document.body.classList.toggle('fullscreen-mode', isFullscreen);
  const appEl = document.getElementById('app');
  if (appEl) appEl.classList.toggle('fullscreen-mode', isFullscreen);

  if (fullscreenBtn) {
    const expandIcon = fullscreenBtn.querySelector('.icon-expand');
    const compressIcon = fullscreenBtn.querySelector('.icon-compress');
    if (expandIcon && compressIcon) {
      expandIcon.style.display = isFullscreen ? 'none' : 'block';
      compressIcon.style.display = isFullscreen ? 'block' : 'none';
    }
    fullscreenBtn.title = isFullscreen ? 'Restore Window (Ctrl+Alt+F)' : 'Fullscreen Overlay (Ctrl+Alt+F)';
  }
  showToast(isFullscreen ? '📺 已切换至全屏模式' : '🪟 已切换至小窗口模式');

  updateFluidTypography();
  adjustScroll();
  updateInteractiveRects();
  restartTitleMarquee();
}

if (fullscreenBtn) {
  fullscreenBtn.addEventListener('click', () => {
    if (window.electronAPI && window.electronAPI.toggleFullscreen) {
      window.electronAPI.toggleFullscreen().then(isFull => {
        if (typeof isFull === 'boolean') updateFullscreenUI(isFull);
      });
    }
  });
}

if (window.electronAPI && window.electronAPI.onFullscreenChanged) {
  window.electronAPI.onFullscreenChanged((_, isFull) => {
    if (typeof isFull === 'boolean') updateFullscreenUI(isFull);
  });
}

// Check initial fullscreen state on load
if (window.electronAPI && window.electronAPI.isFullscreen) {
  window.electronAPI.isFullscreen().then(isFull => {
    if (typeof isFull === 'boolean' && isFull) {
      updateFullscreenUI(true);
    }
  });
}

if (settingsButton) {
  settingsButton.addEventListener('click', toggleSettings);
}

window.electronAPI.onRequestLyricRects(() => {
  const currentStrokeStyle = localStorage.getItem('lyrics-stroke-style') || 'auto';
  if (currentStrokeStyle !== 'auto') return;
  const container = document.getElementById('lyrics-container');
  const allLines = document.querySelectorAll('.lyric-line');
  if (allLines.length === 0) return;
  const cRect = container ? container.getBoundingClientRect() : { top: 0, bottom: window.innerHeight };

  const visibleRects = [];
  allLines.forEach((line, idx) => {
    line.dataset.index = idx;
    const rect = line.getBoundingClientRect();
    // Only sample lines within visible viewport
    if (rect.bottom >= cRect.top && rect.top <= cRect.bottom) {
      visibleRects.push({
        id: idx,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height
      });
    }
  });

  if (isMiniPlayer) {
    const titleRow = document.getElementById('mini-title-row');
    if (titleRow && !titleRow.classList.contains('hidden')) {
      const trRect = titleRow.getBoundingClientRect();
      visibleRects.push({
        id: 9999,
        x: trRect.x,
        y: trRect.y,
        width: trRect.width,
        height: trRect.height
      });
    }
  }

  window.electronAPI.sendLyricRects(visibleRects);
});

// Listener for automatic background theme updates sent from the main process
window.electronAPI.onAutoThemeUpdate((_, data) => {
  const currentStrokeStyle = localStorage.getItem('lyrics-stroke-style') || 'auto';
  if (currentStrokeStyle !== 'auto') return;
  
  let generalTheme = 'light';
  let lineThemes = [];
  if (typeof data === 'string') {
    generalTheme = data;
  } else if (data && typeof data === 'object') {
    if (data.theme) generalTheme = data.theme;
    if (Array.isArray(data.lines)) lineThemes = data.lines;
    else if (Array.isArray(data)) lineThemes = data;
  }

  // Persist detected general theme on scroller and update all UI elements
  lyricsScroller.dataset.currentTheme = generalTheme;
  applyStrokeStyle(generalTheme);

  // Apply specific per-line themes if available
  if (lineThemes.length > 0) {
    lineThemes.forEach(themeObj => {
      const line = document.querySelector(`.lyric-line[data-index="${themeObj.id}"]`);
      if (line) {
        line.classList.remove('light-bg', 'dark-bg');
        line.classList.add(`${themeObj.theme}-bg`);
      }
    });
  }
});

// Periodically sample background luminance if stroke style is set to 'auto'
setInterval(() => {
  const currentStrokeStyle = localStorage.getItem('lyrics-stroke-style') || 'auto';
  if (currentStrokeStyle === 'auto' && window.electronAPI && window.electronAPI.triggerAutoTheme) {
    window.electronAPI.triggerAutoTheme();
  }
}, 2500);

window.electronAPI.onLyricsUpdate((_, payload) => {
  if (!payload) {
    updateStatus('Status: No lyrics found. Play a song on YouTube Music');
    return;
  }

  // Only update the status bar if LRCLIB mode is not active
  // (status is managed by lrclib-status events in that case)
  if (!lrclibMode) {
    const sourceLabels = {
      'page_synced': 'YouTube Music (synced)',
      'page_static_progressive': 'YouTube Music (static)',
      'page_static_fallback': 'YouTube Music (static)',
      'video_captions_network': 'Video captions',
      'video_captions_dom': 'Video captions',
      'enjoy_music_fallback': 'No lyrics found',
      'no_lyrics': 'No lyrics found'
    };
    const label = sourceLabels[payload.source] || 'Synced';
    updateStatus(`Status: ${label}`);
  }
  
  const rawLines = (payload.source === 'enjoy_music_fallback' || payload.source === 'no_lyrics') 
    ? [] 
    : (payload.all || (payload.current ? [payload.current, payload.next].filter(Boolean) : []));

  // Filter out invalid/placeholder fallback text (e.g. song title shown when lyrics are missing)
  let newLines = [];
  if (Array.isArray(rawLines) && rawLines.length > 0) {
    const isSingleFallback = rawLines.every(l => {
      const text = (typeof l === 'string' ? l : (l?.text || '')).trim().toLowerCase();
      return !text || text === 'enjoy music' || text === 'no lyrics' || text === '未找到歌词' || text === '无可用歌词' || text === 'lyrics not available';
    });
    if (!isSingleFallback) {
      newLines = rawLines;
    }
  }

  // Automatically insert instrumental break lines (intros, interludes, outros) ONLY for timed lyrics
  if (Array.isArray(newLines) && newLines.length > 0 && typeof newLines[0]?.time === 'number') {
    if (window.LyricsEngine && window.LyricsEngine.detectAndInsertInstrumentals) {
      newLines = window.LyricsEngine.detectAndInsertInstrumentals(newLines, payload.durationSec || 0);
    }
  }

  // Stop spinning buttons on lyric reception
  if (newLines.length > 0) {
    if (nextBtn && nextBtn.classList.contains('fetching')) {
      setNextBtnState('active');
    }
    if (lrclibBtn && (lrclibBtn.classList.contains('fetching') || lrclibBtn.classList.contains('fetching-lrclib'))) {
      setLrclibBtnState('active');
    }
  } else {
    // No lyrics found
    if (nextBtn && nextBtn.classList.contains('fetching')) {
      setNextBtnState('error');
    }
  }
  
  // Helper to compare if lyric lines have fundamentally changed (ignoring local translation_en mutations)
  function areLyricsEqual(linesA, linesB) {
    if (linesA === linesB) return true;
    if (!Array.isArray(linesA) || !Array.isArray(linesB)) return false;
    if (linesA.length !== linesB.length) return false;
    for (let i = 0; i < linesA.length; i++) {
      const a = linesA[i];
      const b = linesB[i];
      const textA = typeof a === 'string' ? a : (a?.text || '');
      const textB = typeof b === 'string' ? b : (b?.text || '');
      const timeA = typeof a === 'object' ? a?.time : null;
      const timeB = typeof b === 'object' ? b?.time : null;
      const wordsCountA = Array.isArray(a?.words) ? a.words.length : 0;
      const wordsCountB = Array.isArray(b?.words) ? b.words.length : 0;
      if (textA !== textB || timeA !== timeB || wordsCountA !== wordsCountB) return false;
    }
    return true;
  }

  // Check if the song or lyrics list has actually changed
  const trackTitle = (payload.title || '').trim();
  const trackArtist = (payload.artist || '').trim();
  function normalizeTitleSimple(t) {
    if (!t) return '';
    return t.toLowerCase().replace(/[\(\[\{（【「『［《][^()\[\]{}（）【】「」』］》]*[\)\]\}）】」』］》]/g, ' ').replace(/[^a-z0-9\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uac00-\ud7af]/g, '');
  }
  const normPayload = normalizeTitleSimple(trackTitle);
  const normCurrent = normalizeTitleSimple(currentTrackTitle);
  const isTitleMatch = normPayload && normCurrent && (normPayload === normCurrent || normPayload.includes(normCurrent) || normCurrent.includes(normPayload));
  const trackChanged = Boolean(trackTitle && currentTrackTitle && !isTitleMatch);
  const lyricsChanged = !areLyricsEqual(newLines, currentLines);

  if (trackChanged || lyricsChanged) {
    currentLines = newLines;
    songChanged = true;
    const songKey = 'yttrans_en_' + (trackTitle || currentTrackTitle || '') + '_' + (trackArtist || '');
    if (typeof fetchAndApplyEnglishTranslation === 'function') {
      fetchAndApplyEnglishTranslation(currentLines, songKey);
    }
    if (typeof scheduleAutoMemoryTrim === 'function') scheduleAutoMemoryTrim();
    if (typeof broadcastShareState === 'function') broadcastShareState(true);
  }
  
  if (typeof payload.currentSec === 'number' && payload.currentSec >= 0) {
    lastKnownPlaybackSec = payload.currentSec;
    lastPlaybackUpdateTimestamp = performance.now();
  }
  startWordAnimationLoop();

  // Determine current active index:
  // If lines have numeric timestamps (Netease, TTML, LRCLIB), calculate accurately based on playbackSec
  // Otherwise (e.g. YouTube Music page_synced), ALWAYS respect the native payload.index!
  const hasNumericTimes = Array.isArray(currentLines) && currentLines.length > 0 && typeof currentLines[0]?.time === 'number';
  if (hasNumericTimes && typeof lastKnownPlaybackSec === 'number' && lastKnownPlaybackSec >= 0) {
    let matchedIdx = -1;
    for (let i = 0; i < currentLines.length; i++) {
      if (typeof currentLines[i].time === 'number') {
        if (currentLines[i].time <= lastKnownPlaybackSec) {
          matchedIdx = i;
        } else {
          break;
        }
      }
    }
    currentActiveIndex = matchedIdx;
  } else {
    currentActiveIndex = payload.index !== undefined ? payload.index : 0;
  }

  renderLyrics();
  updateWordStates(lastKnownPlaybackSec);

  // ── Update Mini Player Display & Progress ──
  if (payload.title) {
    setMiniPlayerTitle(payload.title);
  }
  if (payload.artist && miniArtist) {
    miniArtist.textContent = payload.artist;
    miniArtist.title = payload.artist;
  }
  if (typeof payload.currentSec === 'number') {
    currentPlayingSec = payload.currentSec;
    if (miniTimeCurr) miniTimeCurr.textContent = formatTime(currentPlayingSec);
  }
  if (typeof payload.durationSec === 'number' && payload.durationSec > 0) {
    currentSongDurationSec = payload.durationSec;
    if (miniTimeDur) miniTimeDur.textContent = formatTime(currentSongDurationSec);
  }
  if (currentSongDurationSec > 0 && miniProgressFill) {
    const pct = Math.min(100, (currentPlayingSec / currentSongDurationSec) * 100);
    miniProgressFill.style.width = `${pct}%`;
  }
  if (typeof payload.isPlaying === 'boolean') {
    isCurrentlyPlaying = payload.isPlaying;
    document.body.classList.toggle('is-playing', isCurrentlyPlaying);
    const appEl = document.getElementById('app');
    if (appEl) appEl.classList.toggle('is-playing', isCurrentlyPlaying);
    if (isCurrentlyPlaying) {
      lastPlaybackUpdateTimestamp = performance.now();
      startWordAnimationLoop();
    }
    if (miniPlayBtn) {
      const playIcon = miniPlayBtn.querySelector('.icon-play');
      const pauseIcon = miniPlayBtn.querySelector('.icon-pause');
      if (playIcon && pauseIcon) {
        playIcon.style.display = isCurrentlyPlaying ? 'none' : 'block';
        pauseIcon.style.display = isCurrentlyPlaying ? 'block' : 'none';
      }
    }
  }
  if (payload.artwork && miniArtwork) {
    let artUrl = payload.artwork;
    // Upgrade low-res thumbnail (=w60-h60, =s60) to crystal-clear 800x800 master
    artUrl = artUrl.replace(/=w\d+-h\d+[^"]*/g, '=w800-h800-l90-rj');
    artUrl = artUrl.replace(/=s\d+[^"]*/g, '=s800');
    if (miniArtwork.src !== artUrl) {
      miniArtwork.src = artUrl;
    }
    miniArtwork.style.display = 'block';
    if (miniArtworkFallback) miniArtworkFallback.style.display = 'none';
    updateAmbientGlowFromImage(artUrl);
  } else if (!payload.artwork && miniArtworkFallback) {
    if (miniArtwork) miniArtwork.style.display = 'none';
    miniArtworkFallback.style.display = 'flex';
  }
  latestTrackPayload = payload;
  if (typeof broadcastShareState === 'function') broadcastShareState(false);
  updateInteractiveRects();
});

window.electronAPI.onChromeStatus((_, data) => {
  updateStatus('Status: ' + data.message);
  if (data.status === 'disconnected') {
    // Only clear if not currently playing and no song is active
    if (!isCurrentlyPlaying && (!latestTrackPayload || !latestTrackPayload.title)) {
      currentLines = [];
      currentActiveIndex = -1;
      lyricsScroller.style.transform = 'translateY(0px)';
      const appLang = localStorage.getItem('app-language') || 'zh';
      const isZh = appLang === 'zh' || appLang === 'zh-TW';
      const tr = (s) => (appLang === 'zh-TW' ? toTraditionalChinese(s) : s);
      lyricsScroller.innerHTML = `
        <div class="idle-placeholder">
          <div class="idle-title">${isZh ? tr('等待播放歌曲...') : 'Waiting for music...'}</div>
          <div class="idle-sub">${isZh ? tr('YouTube Music 未连接或已暂停播放') : 'YouTube Music is disconnected or paused'}</div>
        </div>
      `;
      showTopControls();
    }
  }
});

// ── Master Settings Synchronizer: updates whenever Settings window saves ──
function applyBgStyle(style) {
  document.body.classList.remove('solid-style', 'glass-style');
  if (style === 'glass') {
    document.body.classList.add('glass-style');
  } else {
    document.body.classList.add('solid-style');
  }
}

let hasAppliedInitialDisplayMode = false;

function syncAllSettings() {
  const enabledModes = getEnabledDisplayModes();
  let savedMode = localStorage.getItem('lyrics-display-mode') || (localStorage.getItem('lyrics-mini-player') === 'true' ? 'album' : 'pure');
  if (!enabledModes.includes(savedMode)) {
    savedMode = enabledModes[0];
    localStorage.setItem('lyrics-display-mode', savedMode);
  }
  if (savedMode && (!hasAppliedInitialDisplayMode || savedMode !== displayMode)) {
    hasAppliedInitialDisplayMode = true;
    setDisplayMode(savedMode, false);
  }

  const ambientGlowOn = localStorage.getItem('lyrics-ambient-glow') !== 'false';
  document.body.classList.toggle('ambient-glow-disabled', !ambientGlowOn);

  isFluidTypography = localStorage.getItem('lyrics-fluid-typography') !== 'false';
  updateFluidTypography();

  const lockedOpacity = localStorage.getItem('lyrics-locked-opacity') || '0';
  document.documentElement.style.setProperty('--locked-bg-opacity', lockedOpacity / 100);

  const bgStyle = localStorage.getItem('lyrics-bg-style') || 'solid';
  applyBgStyle(bgStyle);

  const fontColor = localStorage.getItem('lyrics-font-color') || '#ffffff';
  document.documentElement.style.setProperty('--text-primary', fontColor);

  const glowColor = localStorage.getItem('lyrics-glow-color') || '#00f2fe';
  document.documentElement.style.setProperty('--primary-glow', glowColor);

  const strokeStyle = localStorage.getItem('lyrics-stroke-style') || 'auto';
  if (strokeStyle === 'auto') {
    if (window.electronAPI && window.electronAPI.triggerAutoTheme) window.electronAPI.triggerAutoTheme();
  } else {
    applyStrokeStyle(strokeStyle);
  }

  const hideRefresh = localStorage.getItem('lyrics-hide-refresh-btn') === 'true';
  const leftActions = document.getElementById('left-actions');
  if (leftActions) leftActions.classList.toggle('hide-idle', hideRefresh);

  const savedLyricsMode = localStorage.getItem('lyrics-sync-mode') || 'lrclib_first';
  if (window.electronAPI && window.electronAPI.setLyricsMode) {
    window.electronAPI.setLyricsMode(savedLyricsMode);
  }

  const geminiKey = localStorage.getItem('lyrics-gemini-api-key') || '';
  if (geminiKey && window.electronAPI && window.electronAPI.setGeminiApiKey) {
    window.electronAPI.setGeminiApiKey(geminiKey);
  }

  // Update button tooltips according to current language
  const lang = localStorage.getItem('app-language') || 'zh';
  const isZh = lang === 'zh' || lang === 'zh-TW';
  const tr = (s) => (lang === 'zh-TW' ? toTraditionalChinese(s) : s);
  const fsBtn = document.getElementById('fullscreen-btn');
  if (fsBtn) {
    fsBtn.title = isZh 
      ? tr(isFullscreen ? '还原窗口 (Ctrl+Alt+F)' : '全屏歌词悬浮 (Ctrl+Alt+F)') 
      : (isFullscreen ? 'Restore Window (Ctrl+Alt+F)' : 'Fullscreen Overlay (Ctrl+Alt+F)');
  }
  const miniBtn = document.getElementById('mini-player-btn');
  if (miniBtn) {
    miniBtn.title = isZh ? tr('切换模式与主题 (Ctrl+Alt+P)') : 'Toggle Display Mode & Theme (Ctrl+Alt+P)';
  }
  const ramBtn = document.getElementById('ram-btn');
  if (ramBtn) {
    ramBtn.title = isZh ? tr('一键深度压缩内存') : 'Compress RAM Working Set Memory';
  }
  const playerBtn = document.getElementById('player-btn');
  if (playerBtn) {
    playerBtn.title = isZh ? tr('显示/隐藏 YouTube Music (Ctrl+Alt+M)') : 'Show / Hide YouTube Music (Ctrl+Alt+M)';
  }
  const lockBtn = document.getElementById('fixed-btn');
  if (lockBtn) {
    lockBtn.title = isZh ? tr('锁定穿透模式 (Ctrl+Alt+U)') : 'Lock / Click-Through Mode (Ctrl+Alt+U)';
  }
  const shareBtn = document.getElementById('share-btn');
  if (shareBtn) {
    shareBtn.title = isZh ? tr('手机扫码同屏 / 遥控器') : 'Mobile Remote / Webcast';
  }
  const settingsBtn = document.getElementById('settings-btn');
  if (settingsBtn) {
    settingsBtn.title = isZh ? tr('系统设置 (Ctrl+Alt+S)') : 'Settings (Ctrl+Alt+S)';
  }
  const lrclibBtn = document.getElementById('lrclib-btn');
  if (lrclibBtn) {
    lrclibBtn.title = isZh ? tr('点击匹配网易云 / LRCLIB 歌词') : 'Click to sync with Netease / LRCLIB database';
  }
  const nextBtn = document.getElementById('next-btn');
  if (nextBtn) {
    nextBtn.title = isZh ? tr('歌词有误？点击换下一候选 (Ctrl+Alt+T)') : 'Wrong lyrics? Skip to next candidate (Ctrl+Alt+T)';
  }

  // Update idle placeholder text if currently shown
  const idleTitleEl = lyricsScroller?.querySelector('.idle-title');
  const idleSubEl = lyricsScroller?.querySelector('.idle-sub');
  if (idleTitleEl) idleTitleEl.textContent = isZh ? tr('等待播放歌曲...') : 'Waiting for music...';
  if (idleSubEl) idleSubEl.textContent = isZh ? tr('YouTube Music 未连接或已暂停播放') : 'YouTube Music is disconnected or paused';

  // If lyrics are loaded, re-render so translation / Korean romaji style changes apply immediately
  if (currentLines && currentLines.length > 0) {
    const songKey = 'yttrans_en_' + (currentTrackTitle || '') + '_' + (latestTrackPayload?.artist || '');
    if (typeof fetchAndApplyEnglishTranslation === 'function') {
      fetchAndApplyEnglishTranslation(currentLines, songKey);
    }
    songChanged = true;
    if (typeof renderLyrics === 'function') {
      renderLyrics();
    }
    if (typeof broadcastShareState === 'function') {
      broadcastShareState(true);
    }
  }

  adjustScroll();
  updateInteractiveRects();
}

// Initial sync on startup
syncAllSettings();

// Cross-window synchronized settings update event
window.addEventListener('storage', (e) => {
  syncAllSettings();
});
if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
  window.__TAURI__.event.listen('sync-app-language', (ev) => {
    if (ev && typeof ev.payload === 'string') {
      localStorage.setItem('app-language', ev.payload);
      syncAllSettings();
    }
  });
}

updateStatus('Status: Waiting for sync...');
document.body.classList.add('unlocked');

let offsetToastTimeout = null;

function showToast(label) {
  // 提示删掉 (Toast notifications completely removed per user request)
  const toast = document.getElementById('offset-toast');
  if (toast) {
    toast.remove();
  }
}

window.electronAPI.onLyricsOffsetChanged((_, offsetSec) => {
  const sign = offsetSec >= 0 ? '+' : '';
  const label = offsetSec === 0 ? '⏱ Offset: 0s (reset)' : `⏱ Offset: ${sign}${offsetSec}s`;
  showToast(label);
});

// ── Keydown fallback listener for Ctrl+Alt shortcuts ─────────────────────
window.addEventListener('keydown', (e) => {
  if (e.ctrlKey && e.altKey) {
    const key = e.key.toLowerCase();
    if (key === 'u') {
      e.preventDefault();
      setFixedMode(!isFixed);
    } else if (key === 'p') {
      e.preventDefault();
      cycleDisplayMode();
    } else if (key === 'f') {
      e.preventDefault();
      if (window.electronAPI && window.electronAPI.toggleFullscreen) {
        window.electronAPI.toggleFullscreen().then(isFull => {
          if (typeof isFull === 'boolean') updateFullscreenUI(isFull);
        });
      }
    } else if (key === 'm' || key === 'arrowup') {
      e.preventDefault();
      if (window.electronAPI && window.electronAPI.showPlayer) {
        window.electronAPI.showPlayer();
      }
    } else if (key === 'n' || key === 'arrowdown') {
      e.preventDefault();
      if (window.electronAPI && window.electronAPI.hidePlayer) {
        window.electronAPI.hidePlayer();
      }
    } else if (key === 'r') {
      e.preventDefault();
      setLrclibBtnState('fetching-lrclib');
      showToast('🎵 Ctrl+Alt+R: 正在搜索 LRCLIB 歌词...');
      window.electronAPI.requestNextLyricsForce('lrclib');
    } else if (key === 't') {
      e.preventDefault();
      setNextBtnState('fetching');
      showToast('🟣 Ctrl+Alt+T: 正在匹配下一候选歌词...');
      window.electronAPI.requestNextLyrics();
    } else if (key === 'y') {
      e.preventDefault();
      setLrclibBtnState('fetching');
      showToast('🔴 Ctrl+Alt+Y: 正在搜索网易云歌词...');
      window.electronAPI.requestNextLyricsForce('netease');
    } else if (key === 'arrowleft') {
      e.preventDefault();
      if (window.electronAPI && window.electronAPI.adjustLyricsOffset) {
        window.electronAPI.adjustLyricsOffset(500);
      }
    } else if (key === 'arrowright') {
      e.preventDefault();
      if (window.electronAPI && window.electronAPI.adjustLyricsOffset) {
        window.electronAPI.adjustLyricsOffset(-500);
      }
    }
  }
});

if (window.electronAPI && window.electronAPI.onPlayerWindowChanged) {
  window.electronAPI.onPlayerWindowChanged((_, isVisible) => {
    if (isVisible) {
      showToast('🎶 正向: 显示 YouTube Music 窗口 (Ctrl+Alt+M / Up)');
    } else {
      showToast('📉 反向: 隐藏 YouTube Music 窗口 & 内存强力压缩 (Ctrl+Alt+N / Down)');
    }
  });
}

// Initial startup synchronizations
setTimeout(() => {
  updateInteractiveRects();
  restartTitleMarquee();
  if (!isFixed) {
    showTopControls();
  }
}, 300);

// ══════════════════════════════════════════════════════════════════
// 📱 WIRELESS REMOTE SHARE & SUB-SCREEN ENGINE (CLOUD & LAN SYNC)
// ══════════════════════════════════════════════════════════════════
const CLOUD_REMOTE_BASE_URL = 'https://tarry-dugout-jv889.ship.place/';
let shareRoomId = localStorage.getItem('ytlyrics-share-room') || Math.floor(100000 + Math.random() * 900000).toString();
let shareMqttClient = null;
let lastBroadcastTimestamp = 0;
let latestTrackPayload = null;

// ⚡ Auto Memory Optimization Manager
let autoMemoryTrimTimer = null;
function scheduleAutoMemoryTrim() {
  if (autoMemoryTrimTimer) clearTimeout(autoMemoryTrimTimer);
  autoMemoryTrimTimer = setTimeout(() => {
    if (window.electronAPI && window.electronAPI.compressRam) {
      window.electronAPI.compressRam();
      console.log('[Memory] Auto-trimmed process and WebView2 memory after song stabilize.');
    }
  }, 4000);
}

// Share Button -> Opens Independent Native Window (styled like settings)
const shareBtn = document.getElementById('share-btn');
if (shareBtn) {
  shareBtn.addEventListener('click', () => {
    if (window.electronAPI && window.electronAPI.openShareWindow) {
      window.electronAPI.openShareWindow();
    }
  });
}

// Listen for storage changes from share window (e.g. if room was refreshed)
window.addEventListener('storage', (e) => {
  if (e.key === 'ytlyrics-share-room' && e.newValue && e.newValue !== shareRoomId) {
    shareRoomId = e.newValue;
    if (shareMqttClient) {
      try { shareMqttClient.end(); } catch (err) {}
      shareMqttClient = null;
    }
    initMqttClient();
  }
});

function initMqttClient() {
  if (shareMqttClient && (shareMqttClient.connected || shareMqttClient.reconnecting)) {
    return;
  }
  if (!window.mqtt) {
    console.warn('[MQTT] MQTT.js not loaded yet.');
    return;
  }
  const brokerUrl = 'wss://broker.emqx.io:8084/mqtt';
  const clientId = 'ytlyrics-desktop-' + Math.random().toString(16).substring(2, 10);
  const cmdTopic = `ytlyrics/room/${shareRoomId}/cmd`;

  try {
    shareMqttClient = window.mqtt.connect(brokerUrl, {
      clientId,
      clean: true,
      connectTimeout: 5000,
      reconnectPeriod: 3000
    });

    shareMqttClient.on('connect', () => {
      console.log('[MQTT] Desktop client connected to cloud broker. Listening on:', cmdTopic);
      shareMqttClient.subscribe(cmdTopic);
      broadcastShareState(true);
    });

    shareMqttClient.on('message', (topic, payload) => {
      if (topic === cmdTopic) {
        try {
          const cmd = JSON.parse(payload.toString());
          handleRemoteCommand(cmd);
        } catch (e) {
          console.error('[MQTT] Failed to parse remote cmd:', e);
        }
      }
    });

    shareMqttClient.on('close', () => {
      console.log('[MQTT] Cloud broker disconnected, will retry...');
    });
  } catch (err) {
    console.error('[MQTT] Connect error:', err);
  }
}

function handleRemoteCommand(cmd) {
  if (!cmd || !cmd.action) return;
  console.log('[Remote Cmd Received from Mobile]:', cmd.action, cmd.value);
  showToast('📱 收到移动端遥控: ' + cmd.action);
  switch (cmd.action) {
    case 'request_state':
      broadcastShareState(true);
      break;
    case 'toggle_play':
    case 'play_pause':
    case 'playPause':
      if (window.electronAPI && window.electronAPI.mediaControl) {
        window.electronAPI.mediaControl('play_pause');
      }
      break;
    case 'next_track':
    case 'next':
      if (window.electronAPI && window.electronAPI.mediaControl) {
        window.electronAPI.mediaControl('next');
      }
      break;
    case 'prev_track':
    case 'prev':
    case 'previous':
      if (window.electronAPI && window.electronAPI.mediaControl) {
        window.electronAPI.mediaControl('prev');
      }
      break;
    case 'seek':
      if (window.electronAPI && window.electronAPI.mediaControl) {
        window.electronAPI.mediaControl('seek', cmd.value);
      }
      break;
    case 'adjust_offset':
      if (window.electronAPI && window.electronAPI.adjustLyricsOffset) {
        window.electronAPI.adjustLyricsOffset(cmd.value || 500);
      }
      break;
    case 'request_next_lyrics':
      if (window.electronAPI && window.electronAPI.requestNextLyrics) {
        window.electronAPI.requestNextLyrics();
      }
      break;
    case 'set_theme':
      if (typeof cmd.value === 'string' && typeof setDisplayMode === 'function') {
        setDisplayMode(cmd.value);
        broadcastShareState(true);
      }
      break;
  }
}

let lastSentLyricsJson = '';

function broadcastShareState(force = false) {
  if (!shareMqttClient || !shareMqttClient.connected) return;
  const now = performance.now();
  if (!force && (now - lastBroadcastTimestamp < 80)) return;
  lastBroadcastTimestamp = now;

  const stateTopic = `ytlyrics/room/${shareRoomId}/state`;
  const transLang = localStorage.getItem('lyrics-trans-lang') || 'zh';
  const useTradShare = isTraditionalModeActive();
  const processedLines = (currentLines || []).map(l => {
    const rawText = (typeof l === 'string') ? l : (l?.text || '');
    const convText = (useTradShare && isPureChineseText(rawText)) ? toTraditionalChinese(rawText) : rawText;
    const rawTrans = (transLang === 'en' && l?.translation_en) ? l.translation_en : (l?.translation || '');
    const convTrans = (transLang !== 'en' && useTradShare && rawTrans) ? toTraditionalChinese(rawTrans) : rawTrans;
    return {
      ...(typeof l === 'object' ? l : { text: l }),
      text: convText,
      romaji: (typeof getEffectiveRomaji === 'function') ? getEffectiveRomaji(l) : (l?.romaji || ''),
      translation: convTrans
    };
  });
  const lyricsJson = JSON.stringify(processedLines);
  const hasLyricsChanged = (lyricsJson !== lastSentLyricsJson);

  if (force || hasLyricsChanged) {
    lastSentLyricsJson = lyricsJson;
    const trackInfo = {
      title: currentTrackTitle || (latestTrackPayload?.title || ''),
      artist: (latestTrackPayload?.artist || ''),
      artwork: (latestTrackPayload?.artwork || ''),
      duration: (latestTrackPayload?.durationSec || 0)
    };

    const payload = {
      type: 'full',
      track: trackInfo,
      isPlaying: isCurrentlyPlaying,
      activeIdx: currentActiveIndex,
      position: lastKnownPlaybackSec,
      displayMode: displayMode,
      lyrics: processedLines,
      t: Date.now()
    };
    shareMqttClient.publish(stateTopic, JSON.stringify(payload), { qos: 0 });
  } else {
    // Ultra-lightweight ~90 byte packet sent at high frequency with zero delay
    const payload = {
      type: 'sync',
      isPlaying: isCurrentlyPlaying,
      activeIdx: currentActiveIndex,
      position: lastKnownPlaybackSec,
      displayMode: displayMode,
      t: Date.now()
    };
    shareMqttClient.publish(stateTopic, JSON.stringify(payload), { qos: 0 });
  }
}

// Auto-start MQTT client in background so phone connects immediately
setTimeout(() => {
  initMqttClient();
}, 1200);

// High-precision position heartbeat every 400ms during playback to keep remote sub-screen locked in 0-delay sync
setInterval(() => {
  if (isCurrentlyPlaying) {
    broadcastShareState(false);
  }
}, 400);

// =========================================================================
// PERSONA 3 RELOAD (P3R) 3D CHARACTER & SOUNDS ENGINE
// =========================================================================

function initP3RSounds() {
  if (!p3rAudioSplash) {
    p3rAudioSplash = new Audio('sounds/splash.wav');
    p3rAudioBubbles = new Audio('sounds/bubbles.wav');
    p3rAudioMenu = new Audio('sounds/menu1.wav');
  }
}

function playP3RMenuSound() {
  if (displayMode === 'p3r') {
    initP3RSounds();
    try {
      if (p3rAudioMenu) {
        p3rAudioMenu.currentTime = 0;
        p3rAudioMenu.volume = 0.4;
        p3rAudioMenu.play().catch(() => {});
      }
    } catch (e) {}
  }
}

function initOrPlayP3R() {
  initP3RSounds();

  // 1. Play P3R entry sounds (splash + bubbles)
  try {
    if (p3rAudioSplash) {
      p3rAudioSplash.currentTime = 0;
      p3rAudioSplash.volume = 0.45;
      p3rAudioSplash.play().catch(() => {});
    }
    if (p3rAudioBubbles) {
      p3rAudioBubbles.currentTime = 0;
      p3rAudioBubbles.volume = 0.35;
      p3rAudioBubbles.play().catch(() => {});
    }
  } catch (e) {}

  // 2. Lazy-load and play Official P3RE Videos: Intro (fv_movie1) -> Loop (fv_movie2)
  const videoIntro = document.getElementById('p3r-video-intro');
  const videoLoop = document.getElementById('p3r-video-loop');

  if (videoLoop) {
    if (!videoLoop.getAttribute('src') && videoLoop.dataset.src) {
      videoLoop.src = videoLoop.dataset.src;
    }
    videoLoop.play().catch(() => {});
  }

  if (videoIntro) {
    if (!videoIntro.getAttribute('src') && videoIntro.dataset.src) {
      videoIntro.src = videoIntro.dataset.src;
    }
    videoIntro.style.display = 'block';
    videoIntro.style.opacity = '1';
    videoIntro.currentTime = 0;
    videoIntro.play().catch(() => {});

    videoIntro.onended = () => {
      videoIntro.style.opacity = '0';
      setTimeout(() => {
        videoIntro.style.display = 'none';
        videoIntro.pause();
        videoIntro.removeAttribute('src');
        videoIntro.load();
      }, 400);
    };
  }
}

function stopP3R() {
  const videoIntro = document.getElementById('p3r-video-intro');
  const videoLoop = document.getElementById('p3r-video-loop');
  if (videoIntro) {
    videoIntro.pause();
    videoIntro.style.display = 'none';
    if (videoIntro.getAttribute('src')) {
      videoIntro.removeAttribute('src');
      videoIntro.load();
    }
  }
  if (videoLoop) {
    videoLoop.pause();
    if (videoLoop.getAttribute('src')) {
      videoLoop.removeAttribute('src');
      videoLoop.load();
    }
  }
}

// Listen to Launcher live updates
if (window.__TAURI__ && window.__TAURI__.event) {
  window.__TAURI__.event.listen('sync-display-mode', (ev) => {
    if (ev && ev.payload && typeof setDisplayMode === 'function') {
      setDisplayMode(ev.payload, true);
    }
  });

  window.__TAURI__.event.listen('sync-translation-settings', (ev) => {
    if (ev && ev.payload) {
      if (typeof ev.payload.enabled === 'boolean') {
        localStorage.setItem('lyrics-translation-enabled', ev.payload.enabled ? 'true' : 'false');
      }
      if (ev.payload.lang) {
        localStorage.setItem('lyrics-translation-lang', ev.payload.lang);
        localStorage.setItem('lyrics-trans-lang', ev.payload.lang);
      }
      if (typeof syncAllSettings === 'function') {
        syncAllSettings();
      }
    }
  });
}



