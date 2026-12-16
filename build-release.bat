@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"

echo ==================================================
echo   BUILD RELEASE - PHAN MEM CHAM CONG
echo ==================================================
echo.

echo [0/2] Stopping running app processes (if any)...
taskkill /F /IM "desktop-app.exe" /T >nul 2>&1
taskkill /F /IM "Attendance Control Panel.exe" /T >nul 2>&1
taskkill /F /IM "server-core.exe" /T >nul 2>&1
timeout /t 1 /nobreak >nul

echo [1/2] Building Web Admin (apps/web-admin)...
call npm --workspace=apps/web-admin run build
if errorlevel 1 (
    echo.
    echo [ERROR] Build Web Admin that bai!
    pause
    exit /b 1
)

echo.
echo [2/2] Building Rust Release (desktop-app, server-core)...
cargo build --release -p desktop-app -p server-core
if errorlevel 1 (
    echo.
    echo [ERROR] Build Rust Release that bai!
    pause
    exit /b 1
)

echo.
echo ==================================================
echo   BUILD RELEASE THANH CONG!
echo   - target\release\desktop-app.exe
echo   - target\release\server-core.exe
echo ==================================================
pause
