# 🎵 LyricFlow

⚡ **An ultra-lightweight, low-memory, multi-theme desktop lyrics overlay with glassmorphism aesthetics**, built with **Tauri v2 + Rust + Web technologies** for desktop music streaming (currently featuring a built-in YouTube Music standalone player, with more platforms planned).

---

## 🌟 Key Features

### 🎭 Four Immersive Display Themes
1. **Pure Lyrics**: Minimal, distraction-free lyrics display with automatic centered alignment in both windowed and fullscreen modes.
2. **Album Card**: Sleek album artwork with hover playback controls on the left and smoothly scrolling bilingual/romanized lyrics on the right.
3. **Persona 5 Royal (P5R)**: Bold black, white, and red cutout geometry, skewed typography, and signature star animations inspired by *Persona 5 Royal*.
4. **Persona 3 Reload (P3RE)**: Deep-sea moonlight looping video background (FV Movie), Full Moon Protocol accents, and *Persona 3 Reload* motion effects.

> **Customizable Theme Toggle Pool**: Tick the exact themes you want in the Launcher (at least one) so `Ctrl+Alt+P` cycles only through your favorites.

### 🌐 Smart Bilingual Translation & Phonetics
* **Bidirectional Chinese / English Translation**: Seamlessly translates Chinese, Japanese, and Korean lyrics into **English** or **Chinese**.
* **Switchable Translation Backends**:
  * **Google Gemini AI**: Context-aware, natural, and poetic lyric translations.
  * **Google Translate**: Ultra-fast direct translation with near-instant rendering.
* **Romaji & Phonetics**: Automatic Japanese Romaji and Korean romanization (Revised Romanization or Chinese homophones).

### 🎯 Multi-Tier Hybrid Lyric Pipeline
* **Tier 1 — Kugou KRC Word-by-Word Sync**: Millisecond-accurate karaoke-style word highlighting.
* **Tier 2 — Netease Cloud Music**: Supports word-by-word and line-by-line synced lyrics with smart title cleaning and fuzzy matching variants.
* **Tier 3 — LRCLIB**: Extensive international catalog with ±2s duration verification.
* **Tier 4 — Built-in Player Live Extraction**: Directly captures playback state and native lyrics from the embedded standalone player.

### 📱 Wireless Second Screen (Web Remote)
* Click the **Share** icon on the overlay to generate a local network QR code.
* Scan with a phone or tablet to open a live companion screen in any browser:
  * Interactive **Three.js WebGL 3D** Makoto Yuki scene.
  * Real-time synced album cover, playback progress, and scrolling lyrics.

### ⚡ Native Performance & Desktop Integration
* **Frameless & Click-Through**: When locked (`Ctrl+Alt+U`), mouse clicks pass straight through so it never interrupts work or fullscreen games.
* **Native Rust Win32 GDI Luminance Sensor**: Samples screen brightness behind the overlay in under 1 ms to adapt text outline and contrast automatically over any wallpaper.
* **One-Click RAM Compression (Working Set Optimizer)**: Built-in Win32 `EmptyWorkingSet` trimming keeps background memory usage around **30–50 MB**.
* **Synced EN / 中文 UI**: Instant language switching synchronized across the Launcher, Settings panel, and Overlay.

---

## 🚀 Performance Comparison (vs. Traditional Electron)

| Metric | Traditional Electron | Tauri v2 + Rust (LyricFlow) | Improvement |
| :--- | :--- | :--- | :--- |
| **Executable Size** | ~180 MB | **~25 MB** | ⬇️ **85%+ smaller** |
| **Idle Memory (RAM)** | 180 – 300 MB | **30 – 50 MB** | ⬇️ **80%+ less RAM** |
| **Background Brightness Sampling** | ~50 ms (screenshot stream) | **< 1 ms (Win32 GDI)** | ⚡ **50x+ faster** |
| **Cold Startup Time** | 2 – 3 seconds | **Near-instant** | ⚡ **Snappy launch** |

---

## 📁 Project Structure

```text
.
├── src/                          # Frontend UI & Rendering (HTML / CSS / JS / Assets)
│   ├── index.html                # Main lyrics overlay window
│   ├── launcher.html             # Startup launcher & theme toggle pool
│   ├── settings.html             # Preferences window (EN/ZH, themes, AI keys, cache)
│   ├── share.html                # LAN wireless second-screen QR panel
│   ├── styles.css                # Glassmorphism, adaptive outlines, P5R & P3RE styles
│   ├── renderer.js               # Lyric rendering controller & animation loop
│   ├── lyrics-engine.js          # Lyric cleaning, timing sync & AI translation engine
│   ├── tauri-bridge.js           # Frontend-to-Rust IPC bridge
│   └── media/                    # P3RE video loop, SVGs, and audio assets
├── src-tauri/                    # Rust Backend Core
│   ├── Cargo.toml                # Rust crate dependencies
│   ├── tauri.conf.json           # Tauri v2 window & app configuration
│   └── src/
│       ├── main.rs               # Application entry point
│       ├── lib.rs                # App state, tray, global shortcuts, settings & local HTTP server
│       ├── kugou.rs              # Kugou KRC decryption & word-level lyric fetcher
│       ├── netease.rs            # Netease Cloud Music Weapi & multi-variant search
│       ├── cdp.rs                # Chrome DevTools Protocol discovery & listener
│       ├── luminance.rs          # Win32 GDI fast screen luminance sampling
│       └── webhook.rs            # Local port 51713 webhook endpoint
├── web-remote/                   # Standalone wireless second-screen web app (Three.js 3D)
├── install_rust_env.bat          # Helper script to install Rust & MSVC Build Tools
├── package.json
└── README.md
```

---

## 🛠️ Setup & Build

### 1. Prerequisites (One-Time Setup)
Building LyricFlow on Windows requires **Node.js**, **Rust**, and **Visual Studio 2022 C++ Build Tools**:
* Install via `winget` in an Administrator PowerShell:
  ```powershell
  winget install --id Rustlang.Rustup -e
  winget install --id Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools;includeRecommended"
  ```
* Or double-click **`install_rust_env.bat`** in the repository root.

### 2. Run in Development Mode
```powershell
npm install
npm run dev
```

### 3. Build Release Executable
```powershell
npm install
cargo build --release --manifest-path src-tauri/Cargo.toml
```
The compiled executable will be generated at:
`src-tauri/target/release/lyricflow.exe`

---

## ⌨️ Default Global Shortcuts

| Shortcut | Action |
| :--- | :--- |
| **`Ctrl + Alt + U`** | **Lock / Unlock Overlay** (unlock to drag, resize, or open settings) |
| **`Ctrl + Alt + P`** | **Cycle Display Theme** (cycles through ticked themes in Launcher) |
| **`Ctrl + Alt + F`** | **Toggle Fullscreen / Windowed Overlay** |
| **`Ctrl + Alt + M`** | **Show / Hide Built-in Standalone Player** |
| **`Ctrl + Alt + N`** | **Hide Player & Trim RAM** |
| **`Ctrl + Alt + T`** | **Next Lyrics Candidate** (skip to the next match if lyrics are off) |
| **`Ctrl + Alt + Y`** | **Force Netease Lyrics Source** |
| **`Ctrl + Alt + R`** | **Force LRCLIB Lyrics Source** |
| **`Ctrl + Alt + ←`** | **Shift Lyrics Earlier (+0.5s)** |
| **`Ctrl + Alt + →`** | **Shift Lyrics Later (-0.5s)** |

---

## 💖 Credits & Acknowledgements

LyricFlow was inspired by many outstanding open-source projects and creators:

### 🎨 Visual Themes & Interaction Design
* **[Electr0ME / P3RE-Web-Effect](https://github.com/Electr0ME/P3RE-Web-Effect)** — *Persona 3 Reload* deep-sea visuals, FV video background, and water ripple effects.
* **[deltea / p3r-pause-menu](https://github.com/deltea/p3r-pause-menu)** & **[Ultipuk / persona_3_reload_pause_menu](https://github.com/Ultipuk/persona_3_reload_pause_menu)** — P3RE pause menu interactions, Makoto Yuki 3D model, caustics filter, and audio references.
* **[LoserDenji / persona5-music-player](https://github.com/LoserDenji/persona5-music-player)** — *Persona 5 Royal* cutout typography, geometric layout, and star animations.
* **[iyinchao / liquid-glass-studio](https://github.com/iyinchao/liquid-glass-studio)** — Liquid glassmorphism, refraction, and specular sheen inspiration.

### 🎵 Lyrics & Music Services
* **[boidushya / better-lyrics](https://github.com/boidushya/better-lyrics)** & **[jayfunc / BetterLyrics](https://github.com/jayfunc/BetterLyrics)** — Pioneers of real-time synced lyrics, romanization, and lyric cleaning.
* **[Binaryify / NeteaseCloudMusicApi](https://github.com/Binaryify/NeteaseCloudMusicApi)** — Netease Cloud Music Weapi protocol and synced lyrics endpoints.
* **[LRCLIB](https://lrclib.net/)** — Open, community-driven synced lyrics API.

### ⚙️ Core Frameworks
* **[Tauri](https://tauri.app/)** — Lightweight, secure, Rust-powered desktop application framework.
* **[Three.js](https://threejs.org/)** — WebGL 3D rendering powering the wireless second-screen companion.

---

## 📄 License & Disclaimer

* This project's source code is licensed under the **[MIT License](LICENSE)**.
* All trademarks, audio, visual assets, character designs, and artistic concepts related to *Persona 5* and *Persona 3 Reload* belong to **[ATLUS](https://www.atlus.co.jp/) / [SEGA](https://www.sega.com/)**. This project is strictly for personal learning, technical research, and non-commercial use.
