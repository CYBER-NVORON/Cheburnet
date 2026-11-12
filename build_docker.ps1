# CheburNet Rust Docker Builder Script
$ErrorActionPreference = "Stop"
Set-Location -LiteralPath $PSScriptRoot

Write-Host "==========================================" -ForegroundColor Cyan
Write-Host "  CheburNet 2.0 (Rust) - Docker Builder   " -ForegroundColor Cyan
Write-Host "==========================================" -ForegroundColor Cyan

# 1. Verify Docker is running
try {
    docker version | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Docker engine is unavailable" }
} catch {
    Write-Error "Docker is not running. Please start Docker Desktop and retry."
    exit 1
}

# 2. Build or verify builder image
Write-Host "[1/3] Checking Docker builder image..." -ForegroundColor Yellow
docker build -t cheburnet-builder -f Dockerfile.builder .
if ($LASTEXITCODE -ne 0) { throw "Docker builder image failed" }

# 3. Compile standalone single executable for Windows
Write-Host "[2/3] Compiling standalone Windows .exe (Rust release)..." -ForegroundColor Yellow
docker run --rm -v "${PWD}:/workspace" -v cheburnet-cargo-cache:/usr/local/cargo/registry cheburnet-builder cargo build --target x86_64-pc-windows-gnu --release --locked
if ($LASTEXITCODE -ne 0) {
    Write-Error "Cargo build failed with exit code $LASTEXITCODE"
    exit $LASTEXITCODE
}

# 4. Copy to dist
Write-Host "[3/3] Packaging single standalone exe into dist/CheburNet.exe..." -ForegroundColor Yellow
if (!(Test-Path "dist")) {
    New-Item -ItemType Directory -Path "dist" | Out-Null
}
try {
    Copy-Item -Path "target\x86_64-pc-windows-gnu\release\cheburnet.exe" -Destination "dist\CheburNet.exe" -Force -ErrorAction Stop
} catch {
    throw "Cannot replace dist\CheburNet.exe. Close the running client and retry. $($_.Exception.Message)"
}

$item = Get-Item "dist\CheburNet.exe"
$sizeMB = [math]::Round($item.Length / 1MB, 2)
Write-Host "==========================================" -ForegroundColor Green
Write-Host " Build succeeded!" -ForegroundColor Green
Write-Host " Output binary: dist\CheburNet.exe ($sizeMB MB)" -ForegroundColor Green
Write-Host " Single standalone .exe with NO folders or DLLs!" -ForegroundColor Green
Write-Host "==========================================" -ForegroundColor Green
