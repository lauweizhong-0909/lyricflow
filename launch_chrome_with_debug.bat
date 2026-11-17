@echo off
echo ==========================================
echo YouTube Music Lyrics Overlay (Tauri)
echo ==========================================
echo Closing existing Chrome processes to free debugging port 9222...
powershell -Command "Stop-Process -Name chrome -Force -ErrorAction SilentlyContinue" >nul 2>&1
timeout /t 2 >nul

echo Starting Chrome with Remote Debugging Enabled (Port 9222)...
start "" "C:\Program Files\Google\Chrome\Application\chrome.exe" --remote-debugging-port=9222 --user-data-dir="%TEMP%\chrome-debug-profile" "https://music.youtube.com"

echo.
echo Chrome has successfully started.
echo Please play a song in Chrome, and the lyrics overlay will sync automatically.
timeout /t 5 >nul
