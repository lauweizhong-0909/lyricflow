# 🎵 YouTube Music Lyrics Overlay (Tauri v2 Edition)

⚡ **极致轻量、超低资源占用、毛玻璃质感（Glassmorphism）与多主题的桌面音乐歌词悬浮窗**。基于 **Tauri v2 + Rust + Web 技术栈** 重构，专为 YouTube Music 打造。

---

## 🌟 核心特性一览

### 🎭 四大沉浸式显示模式
1. **纯净歌词模式（Pure Lyrics）**：专注歌词阅读，无封面遮挡，窗口与全屏均自适应居中对齐。
2. **现代专辑卡片模式（Album Card）**：左侧精致专辑封面与悬浮播放控制器，右侧优雅滚动的双语/罗马音歌词。
3. **Persona 5 Royal 主题（P5R）**：致敬《女神异闻录5 皇家版》黑白红动感剪纸几何美学、不规则字体排版与经典星形动效。
4. **Persona 3 Reload 主题（P3RE）**：深度还原《女神异闻录3 重装版》深海月光全屏动态视频背景（FV Movie）、月相协议标识与理子 Makoto 专属动效。

### 🌐 智能双语多语言翻译引擎
* **中英双向翻译**：支持将中文/日文/韩文歌词无缝翻译为**英文**或**中文**。
* **双翻译后端自由切换**：
  * **Google Gemini AI**：深度理解语义与修辞，提供地道、诗意的歌词翻译。
  * **Google Translate**：极速直译，毫秒级即时呈现。
* **注音与罗马音（Romaji / PinYin）**：日文歌词自动附加罗马音标注，中文拼音注音。

### 🎯 多层回退的高精度逐字歌词管道（Hybrid Lyric Pipeline）
* **Tier 1 - 酷狗 KRC 逐字打轴**：毫秒级精准卡点高亮，享受卡拉OK级跟唱体验。
* **Tier 2 - 网易云音乐 (Netease)**：支持逐字与逐行歌词，内置 10 种智能标题清洗与模糊匹配变体。
* **Tier 3 - LRCLIB 国际歌词库**：覆盖海量日韩欧美流行曲目，支持 ±2s 容差时长精确校验。
* **Tier 4 - YouTube Music CDP 抓取**：通过 Chrome 开发者端口或内嵌播放器直接抓取官方实时字幕与歌词。

### 📱 无线副屏扫码共享（Web Remote Second Screen）
* 点击悬浮窗的 **无线共享** 图标，生成独立局域网二维码。
* 手机、iPad 或任何平板扫码即可在浏览器中开启同步副屏：
  * 搭载 **Three.js 3D WebGL** 实时交互渲染的结城理（Makoto Yuki）角色模型。
  * 实时与桌面端同步歌曲封面、播放进度与滚动歌词。

### ⚡ 极致性能与桌面无缝融合
* **无边框与鼠标点击穿透**：锁定后完全穿透鼠标操作，绝不打扰日常工作或全屏游戏；按 `Ctrl+Alt+U` 一键解锁调整尺寸与位置。
* **Rust 原生 Win32 GDI 屏幕对比度传感器**：直接以微秒级速度读取悬浮窗所在屏幕像素亮度，自动切换深浅色描边与阴影，确保在任何复杂壁纸上字字清晰。
* **一键内存极速压缩（Working Set Optimizer）**：内置 Win32 `EmptyWorkingSet` 引擎，常驻后台内存仅需 **30 ~ 50 MB**。

---

## 🚀 性能对比（与传统 Electron 方案）

| 指标 | 传统 Electron 版 | 新 Tauri v2 + Rust 版 | 优势 |
| :--- | :--- | :--- | :--- |
| **可执行文件体积** | ~180 MB | **~25 MB** | ⬇️ **节省 85%+ 空间** |
| **后台待机内存 (RAM)** | 180 ~ 300 MB | **30 ~ 50 MB** | ⬇️ **节省 80%+ 内存** |
| **背景亮度读取耗时** | ~50ms (截图流) | **< 1ms (Win32 GDI)** | ⚡ **快 50 倍以上** |
| **冷启动加载速度** | 2 ~ 3 秒 | **毫秒级秒开** | ⚡ **极速响应** |

---

## 📁 项目目录结构

```
.
├── src/                          # 前端渲染层 (HTML / CSS / JS / Assets)
│   ├── index.html                # 主悬浮窗界面
│   ├── styles.css                # 毛玻璃、自适应描边、P5R 与 P3RE 样式系统
│   ├── renderer.js               # 歌词渲染控制器与动效调度
│   ├── lyrics-engine.js          # 歌词清洗、逐字时间轴算法与 AI 模块
│   ├── settings.html             # 设置中心（支持中英双语、AI Key、模式选择）
│   ├── share.html                # 无线副屏局域网服务与二维码面板
│   ├── tauri-bridge.js           # 前后端 IPC 桥接层
│   └── media/                    # P3RE 视频循环背景、SVG 及音效资源
├── src-tauri/                    # Rust 后端核心层
│   ├── Cargo.toml                # Rust 依赖声明
│   ├── tauri.conf.json           # Tauri v2 核心配置与窗口管理
│   └── src/
│       ├── main.rs               # 程序入口
│       ├── lib.rs                # 状态管理、托盘、快捷键、设置持久化与本地 HTTP 服务
│       ├── kugou.rs              # 酷狗音乐 KRC 逐字加密解密与提取
│       ├── netease.rs            # 网易云音乐 Weapi 协议与多重变体搜索
│       ├── cdp.rs                # Chrome 调试端口 9222 自动发现与监听
│       ├── luminance.rs          # Win32 GDI 超快取色与亮度自适应模块
│       └── webhook.rs            # 本地 51713 端口 Webhook 接口
├── web-remote/                   # 独立无线副屏 Web 端 (Three.js 3D 模型与歌词同步)
├── launch_all.bat                # 一键启动启动脚本
├── launch_chrome_with_debug.bat  # 启动带 9222 远程调试端口的 Chrome 快捷脚本
├── install_rust_env.bat          # 一键安装 Rust 与 MSVC 编译环境脚本
├── package.json
└── README.md
```

---

## 🛠️ 环境准备与快速构建

### 1. 安装构建依赖环境（仅需一次）
构建本项目需要 **Rust** 与 **Microsoft C++ 生成工具**：
* 可直接在管理员权限终端中通过 `winget` 安装：
  ```powershell
  winget install --id Rustlang.Rustup -e
  winget install --id Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools;includeRecommended"
  ```
* 或直接双击运行根目录下的 **`install_rust_env.bat`**。

### 2. 开发模式运行
在根目录下执行：
```powershell
# 安装 Node 依赖 (Tauri CLI)
npm install

# 启动开发调试窗口
npm run dev
```

### 3. 构建发布版本
```powershell
npm run build
```
编译生成的超轻量单文件 `.exe` 将位于：
`src-tauri/target/release/youtube-music-lyrics-overlay.exe`

---

## ⌨️ 默认快捷键

| 快捷键 | 功能描述 |
| :--- | :--- |
| **`Ctrl + Alt + U`** | **解锁 / 锁定悬浮窗**（解锁后可自由拖动位置、调整宽高、打开设置） |
| **`Ctrl + Alt + P`** | **轮播切换显示模式**（纯歌词 / 现代卡片 / P5R 主题 / P3RE 主题） |
| **`Ctrl + Alt + F`** | **切换全屏 / 窗口悬浮模式** |
| **`Ctrl + Alt + M`** | **显示 / 隐藏内置 YouTube Music 独立播放器窗口** |
| **`Ctrl + Alt + T`** | **切换下一首匹配歌词**（歌词不准时一键跳过） |
| **`Ctrl + Alt + Y`** | **强制切换网易云歌词源** |
| **`Ctrl + Alt + R`** | **强制切换 LRCLIB 歌词源** |
| **`Ctrl + Alt + ←`** | **歌词时间轴提前 0.5 秒** |
| **`Ctrl + Alt + →`** | **歌词时间轴延后 0.5 秒** |

---

## 💖 鸣谢与参考项目 (Credits & Acknowledgements)

本项目在开发过程中，深受开源社区众多杰出项目与创意的启发，在此对以下项目及作者致以衷心的感谢：

### 🎨 主题视觉与交互灵感
* **[Electr0ME / P3RE-Web-Effect](https://github.com/Electr0ME/P3RE-Web-Effect)**：Persona 3 Reload 深海视觉、FV 视频流与水波纹概念。
* **[deltea / p3r-pause-menu](https://github.com/deltea/p3r-pause-menu)** & **[Ultipuk / persona_3_reload_pause_menu](https://github.com/Ultipuk/persona_3_reload_pause_menu)**：P3RE 暂停菜单交互复刻、结城理（Makoto Yuki）3D 模型、焦散滤镜（Caustics）及音效参考。
* **[LoserDenji / persona5-music-player](https://github.com/LoserDenji/persona5-music-player)**：Persona 5 Royal 标志性黑白红剪纸风、不规则几何切割排版与星形动效。
* **[iyinchao / liquid-glass-studio](https://github.com/iyinchao/liquid-glass-studio)**：基于 WebGL/WebGPU 的 Apple Liquid Glass 流体毛玻璃质感、折射与光泽算法。

### 🎵 歌词与音乐服务
* **[boidushya / better-lyrics](https://github.com/boidushya/better-lyrics)** & **[jayfunc / BetterLyrics](https://github.com/jayfunc/BetterLyrics)**：YouTube Music 实时逐字同步歌词、罗马音化与歌词清洗机制的先驱。
* **[Binaryify / NeteaseCloudMusicApi](https://github.com/Binaryify/NeteaseCloudMusicApi)**：网易云音乐 Weapi 协议与逆向打轴歌词接口。
* **[LRCLIB](https://lrclib.net/)**：开放易用的跨国曲库逐行时间轴歌词 API。

### ⚙️ 底层技术框架
* **[Tauri](https://tauri.app/)**：提供极速轻量、安全高效的跨平台桌面应用开发框架。
* **[Three.js](https://threejs.org/)**：为无线副屏提供高性能的 WebGL 3D 渲染支持。

---

## 📄 授权与知识产权声明 (License & Disclaimer)

* 本项目源码遵循 **[MIT 许可证](LICENSE)** 开源。
* 本项目中包含的《Persona 5》（女神异闻录5）与《Persona 3 Reload》（女神异闻录3 重装版）相关的商标、音频、视觉素材、角色设计与艺术概念版权均归 **[ATLUS](https://www.atlus.co.jp/) / [SEGA](https://www.sega.com/)** 所有。本项目仅供个人开发学习、技术研究与非商业交流使用，严禁用于任何商业营利目的。
