@echo off
title YouTube Music Lyrics Overlay Launcher (Tauri)
cd /d "%~dp0"

echo =======================================================
echo  YouTube Music Lyrics Overlay (Tauri - Standalone)
echo =======================================================
echo.

echo [1/2] Closing existing overlay processes...
powershell -Command "Stop-Process -Name youtube-music-lyrics-overlay, msedgewebview2 -Force -ErrorAction SilentlyContinue" >nul 2>&1
ping 127.0.0.1 -n 2 >nul

echo [2/2] Launching YouTube Music Lyrics Overlay ^& Integrated Player...
if exist "%~dp0youtube-music-lyrics-overlay.exe" (
    start "" "%~dp0youtube-music-lyrics-overlay.exe"
) else if exist "%~dp0src-tauri\target\release\youtube-music-lyrics-overlay.exe" (
    start "" "%~dp0src-tauri\target\release\youtube-music-lyrics-overlay.exe"
) else (
    start "" cmd /c "cd /d ""%~dp0"" && npm run dev"
)

echo.
echo =======================================================
echo  Ready! Standalone YouTube Music + Lyrics Overlay running.
echo  No external Chrome browser needed!
echo =======================================================
echo.
ping 127.0.0.1 -n 3 >nul

