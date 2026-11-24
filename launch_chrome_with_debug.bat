@echo off
title YouTube Music Chrome Launcher
echo =======================================================
echo  Starting Chrome with Remote Debugging (Port 9222)
echo  Auto-Restoring Session without Crash Dialog...
echo =======================================================
echo.

set "DEBUG_PROFILE=%TEMP%\chrome-debug-profile"
set "PREFS_FILE=%DEBUG_PROFILE%\Default\Preferences"

echo [1/3] Gracefully closing existing Chrome if needed...
powershell -NoProfile -Command "Get-Process -Name chrome -ErrorAction SilentlyContinue | ForEach-Object { $_.CloseMainWindow() | Out-Null }; Start-Sleep -Milliseconds 600; Stop-Process -Name chrome -Force -ErrorAction SilentlyContinue" >nul 2>&1

echo [2/3] Sanitizing crash flags for silent auto-restore...
powershell -NoProfile -Command "if (Test-Path '%PREFS_FILE%') { $c = [System.IO.File]::ReadAllText('%PREFS_FILE%'); $c = $c -replace '\"exit_type\":\s*\"[^\"]+\"', '\"exit_type\":\"Normal\"'; $c = $c -replace '\"exited_cleanly\":\s*false', '\"exited_cleanly\":true'; [System.IO.File]::WriteAllText('%PREFS_FILE%', $c) }" >nul 2>&1

echo [3/3] Launching Chrome with automatic session restoration...
set "CHROME_BIN="
if exist "C:\Program Files\Google\Chrome\Application\chrome.exe" set "CHROME_BIN=C:\Program Files\Google\Chrome\Application\chrome.exe"
if not defined CHROME_BIN if exist "C:\Program Files (x86)\Google\Chrome\Application\chrome.exe" set "CHROME_BIN=C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"
if not defined CHROME_BIN if exist "%LOCALAPPDATA%\Google\Chrome\Application\chrome.exe" set "CHROME_BIN=%LOCALAPPDATA%\Google\Chrome\Application\chrome.exe"

if defined CHROME_BIN (
    start "" "%CHROME_BIN%" --remote-debugging-port=9222 --user-data-dir="%DEBUG_PROFILE%" --restore-last-session --hide-crash-restore-bubble --no-first-run --no-default-browser-check "https://music.youtube.com"
    echo Chrome has started successfully with session restored!
) else (
    echo Could not locate Chrome installation path!
)

timeout /t 3 >nul
