/**
 * tauri-bridge.js
 * Drop-in compatibility bridge providing window.electronAPI via Tauri v2 API.
 * This guarantees renderer.js functions with 100% fidelity without rewriting UI code.
 */

(function () {
  const getTauri = () => window.__TAURI__;

  async function invoke(cmd, args = {}) {
    for (let i = 0; i < 50; i++) {
      const tauri = window.__TAURI__;
      if (tauri && tauri.core && tauri.core.invoke) {
        return await tauri.core.invoke(cmd, args);
      }
      await new Promise(r => setTimeout(r, 50));
    }
    console.warn(`[Tauri Bridge] invoke('${cmd}') timed out.`);
    return null;
  }

  async function listen(eventName, handler) {
    for (let i = 0; i < 50; i++) {
      const tauri = window.__TAURI__;
      if (tauri && tauri.event && tauri.event.listen) {
        try {
          return await tauri.event.listen(eventName, (event) => {
            handler(null, event.payload);
          });
        } catch (e) {
          console.error(`[Tauri Bridge] Failed to listen to ${eventName}:`, e);
          return null;
        }
      }
      await new Promise(r => setTimeout(r, 50));
    }
    console.warn(`[Tauri Bridge] Timed out waiting for window.__TAURI__.event for '${eventName}'`);
    return null;
  }

  window.electronAPI = {
    setClickThrough: async (enabled) => {
      return await invoke('set_click_through', { enabled: Boolean(enabled) });
    },
    togglePlayer: () => {
      invoke('toggle_player_window');
    },
    showPlayer: () => {
      invoke('show_player_window');
    },
    hidePlayer: () => {
      invoke('hide_player_window');
    },
    onPlayerWindowChanged: (callback) => {
      listen('player-window-changed', callback);
    },
    compressRam: () => {
      invoke('compress_ram');
    },
    toggleFullscreen: async () => {
      return await invoke('toggle_fullscreen');
    },
    isFullscreen: async () => {
      return await invoke('is_fullscreen');
    },
    onFullscreenChanged: (callback) => {
      listen('fullscreen-changed', callback);
    },
    minimize: async () => {
      return await invoke('window_action', { action: 'minimize' });
    },
    close: async () => {
      return await invoke('window_action', { action: 'close' });
    },
    onLyricsUpdate: (callback) => {
      listen('lyrics-update', callback);
    },
    onLockStateChanged: (callback) => {
      listen('lock-state-changed', callback);
    },
    onChromeStatus: (callback) => {
      listen('chrome-status', callback);
    },
    onAutoThemeUpdate: (callback) => {
      listen('auto-theme-update', callback);
    },
    triggerAutoTheme: () => {
      invoke('trigger_auto_theme');
    },
    onRequestLyricRects: (callback) => {
      listen('request-lyric-rects', callback);
    },
    sendLyricRects: (rects) => {
      invoke('lyric_rects', { rects });
    },
    // LRCLIB manual sync
    requestLrclib: () => {
      invoke('request_lrclib');
    },
    onLrclibStatus: (callback) => {
      listen('lrclib-status', callback);
    },
    // AI sync & lyrics refresh
    requestNextLyrics: () => {
      invoke('request_next_lyrics');
    },
    setGeminiApiKey: (key) => {
      return invoke('set_gemini_api_key', { key });
    },
    getGeminiApiKey: () => {
      return invoke('get_gemini_api_key');
    },
    setNvidiaApiKey: (key) => {
      return invoke('set_nvidia_api_key', { key });
    },
    getNvidiaApiKey: () => {
      return invoke('get_nvidia_api_key');
    },
    setAiPriority: (priority) => {
      return invoke('set_ai_priority', { priority });
    },
    getAiPriority: () => {
      return invoke('get_ai_priority');
    },
    onAiSyncStatus: (callback) => {
      listen('ai-sync-status', callback);
    },
    onTriggerRefreshShortcut: (callback) => {
      listen('trigger-refresh-shortcut', callback);
    },
    onTriggerRefreshLrclib: (callback) => {
      listen('trigger-refresh-lrclib', callback);
    },
    onTriggerRefreshNetease: (callback) => {
      listen('trigger-refresh-netease', callback);
    },
    requestNextLyricsForce: (provider) => {
      invoke('request_next_lyrics_force', { provider });
    },
    onNeteaseRetryProgress: (callback) => {
      listen('netease-retry-progress', callback);
    },
    // Temporarily allow mouse interaction on buttons even when locked
    setMouseInteractive: (interactive) => {
      invoke('set_mouse_interactive', { interactive: Boolean(interactive) });
    },
    setLyricsMode: (mode) => {
      invoke('set_lyrics_mode', { mode });
    },
    onLyricsOffsetChanged: (callback) => {
      listen('lyrics-offset-changed', callback);
    },
    adjustLyricsOffset: async (deltaMs) => {
      return await invoke('adjust_lyrics_offset', { deltaMs });
    },
    startDragging: () => {
      invoke('start_dragging');
    },
    mediaControl: (action, value = null) => {
      return invoke('media_control', { action, value });
    },
    openSettingsWindow: () => {
      invoke('open_settings_window');
    },
    openLauncherWindow: () => {
      invoke('open_launcher_window');
    },
    openShareWindow: () => {
      invoke('open_share_window');
    },
    onToggleMiniPlayer: (callback) => {
      listen('toggle-mini-player', callback);
    },
    setInteractiveRects: (rects) => {
      return invoke('set_interactive_rects', { rects });
    },
    onCursorInteractiveChanged: (callback) => {
      listen('cursor-interactive-changed', callback);
    },
    getLanIp: async () => {
      return await invoke('get_lan_ip');
    }
  };

  console.log('[Tauri Bridge] window.electronAPI successfully mounted.');
})();