$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Write-Host "=== 1. Build Web Admin (nhung vao server) ===" -ForegroundColor Cyan
npm --workspace=apps/web-admin run build
if ($LASTEXITCODE -ne 0) { throw "Build web-admin that bai" }

Write-Host "=== 2. Build Rust Release (desktop-app) ===" -ForegroundColor Cyan
rustup run stable-x86_64-pc-windows-gnu cargo build --release -p desktop-app
if ($LASTEXITCODE -ne 0) { throw "Build Rust release that bai" }

$OutRoot = Join-Path $Root "dist-portable"
$PkgDir = Join-Path $OutRoot "AttendanceControlPanel"
$ZipPath = Join-Path $OutRoot "AttendanceControlPanel_Portable.zip"

if (Test-Path $PkgDir) { Remove-Item -Recurse -Force $PkgDir }
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
New-Item -ItemType Directory -Force -Path $PkgDir | Out-Null

Copy-Item (Join-Path $Root "target\release\desktop-app.exe") (Join-Path $PkgDir "Attendance Control Panel.exe")
Copy-Item (Join-Path $Root "target\release\WebView2Loader.dll") (Join-Path $PkgDir "WebView2Loader.dll")
Copy-Item -Recurse (Join-Path $Root "migrations") (Join-Path $PkgDir "migrations")

$Guide = @"
ATTENDANCE CONTROL PANEL - BAN PORTABLE (WINDOWS 64-BIT)
========================================================

1. CACH CHAY:
   - Chay truc tiep file: Attendance Control Panel.exe
   - Luon giu file "WebView2Loader.dll" va thu muc "migrations" nam cung thu muc voi file .exe.
   - Du lieu SQLite, cau hinh va file backup (.zip) se tu dong luu trong thu muc "data".

2. TRUY CAP WEBAPP:
   - Tren may chu: http://localhost:8080
   - Tren may khac cung mang LAN: xem URL LAN trong Attendance Control Panel.
   - Tai khoan mac dinh: admin / admin123 (nen doi mat khau sau khi dang nhap).

3. MO FIREWALL & CHAY TREN MAY MOI:
   - Neu may chua mo cong 8080, hay bam nut "Mo Port Firewall" tren Attendance Control Panel
     (hoac chuot phai vao file .exe -> Run as administrator).
   - Neu Windows SmartScreen hien canh bao lan dau -> chon "More info" -> "Run anyway".
   - Tren Windows 10 qua cu chua co Microsoft Edge WebView2 Runtime, vui long cai WebView2 Runtime
     tu Microsoft.
"@
Set-Content -Path (Join-Path $PkgDir "HUONG_DAN_CHAY.txt") -Value $Guide -Encoding UTF8

Write-Host "=== 3. Dong goi ZIP Portable ===" -ForegroundColor Cyan
Compress-Archive -Path "$PkgDir\*" -DestinationPath $ZipPath -CompressionLevel Optimal

Write-Host "=== HOAN TAT ===" -ForegroundColor Green
Write-Host "Thu muc Portable: $PkgDir"
Write-Host "File ZIP:         $ZipPath"
