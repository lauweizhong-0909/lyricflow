@echo off
title Install Rust and C++ Build Tools for Tauri
cd /d "%~dp0"

echo ====================================================================
echo  Tauri Environment Installer (Rust + Microsoft Visual C++ Build Tools)
echo ====================================================================
echo.
echo Installing Rustup and MSVC Build Tools via winget...
echo.

winget install --id Rustlang.Rustup -e --accept-package-agreements --accept-source-agreements
if %ERRORLEVEL% neq 0 (
    echo Winget install failed or needs elevation. You can also download Rust manually at:
    echo https://rustup.rs/
)

echo.
echo Installing Visual Studio Build Tools with C++ workload...
winget install --id Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools;includeRecommended" --accept-package-agreements --accept-source-agreements

echo.
echo ====================================================================
echo  Installation completed! Please restart your terminal/PowerShell
echo  to refresh PATH environment variables.
echo ====================================================================
pause
