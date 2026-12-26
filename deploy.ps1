param(
    [string]$DeployTo = "",
    [switch]$Launch,
    [switch]$SkipTests,
    [switch]$Offline,
    [switch]$Push
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $Root

# Read version from Cargo.toml
$CargoToml = Get-Content -LiteralPath (Join-Path $Root "Cargo.toml") -Raw
if ($CargoToml -match 'version\s*=\s*"([^"]+)"') {
    $Version = $Matches[1]
} else {
    $Version = "1.0.0"
}

Write-Host "=== GlassClean v$Version Automated Build & Deploy ===" -ForegroundColor Cyan

$CargoFlags = @()
if ($Offline) { $CargoFlags += "--offline" }

if (-not $SkipTests) {
    Write-Host "`n[1/4] Running unit tests..." -ForegroundColor Yellow
    cargo test @CargoFlags
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed with exit code $LASTEXITCODE" }
} else {
    Write-Host "`n[1/4] Skipping tests (-SkipTests)." -ForegroundColor DarkGray
}

Write-Host "`n[2/4] Building release binary..." -ForegroundColor Yellow
cargo build --release @CargoFlags
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed with exit code $LASTEXITCODE" }

$ExeSource = Join-Path $Root "target\release\glass-clean.exe"
if (-not (Test-Path -LiteralPath $ExeSource)) {
    throw "Release binary not found at $ExeSource"
}

Write-Host "`n[3/4] Packaging dist bundle..." -ForegroundColor Yellow
$DistRoot = Join-Path $Root "dist"
$ReleaseName = "GlassClean-v$Version-win64"
$StageDir = Join-Path $DistRoot $ReleaseName
$ZipPath = Join-Path $DistRoot "$ReleaseName.zip"

if (Test-Path -LiteralPath $StageDir) { Remove-Item -LiteralPath $StageDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item -LiteralPath $ExeSource -Destination (Join-Path $StageDir "glass-clean.exe") -Force
Copy-Item -LiteralPath (Join-Path $Root "README.md") -Destination (Join-Path $StageDir "README.md") -Force

if (Test-Path -LiteralPath $ZipPath) { Remove-Item -LiteralPath $ZipPath -Force }
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -Force

$SizeMB = [math]::Round((Get-Item -LiteralPath $ExeSource).Length / 1MB, 2)
Write-Host "Packaged: $ZipPath (exe size: $SizeMB MB)" -ForegroundColor Green

Write-Host "`n[4/4] Deploying..." -ForegroundColor Yellow
if ($DeployTo -ne "") {
    if (-not (Test-Path -LiteralPath $DeployTo)) {
        New-Item -ItemType Directory -Force -Path $DeployTo | Out-Null
    }
    $DeployedExe = Join-Path $DeployTo "glass-clean.exe"
    Copy-Item -LiteralPath $ExeSource -Destination $DeployedExe -Force
    Write-Host "Deployed to: $DeployedExe" -ForegroundColor Green
    $LaunchTarget = $DeployedExe
} else {
    Write-Host "No -DeployTo folder specified; binary is ready in $StageDir" -ForegroundColor Green
    $LaunchTarget = Join-Path $StageDir "glass-clean.exe"
}

if ($Push) {
    Write-Host "`nPushing main and tags to origin..." -ForegroundColor Yellow
    git -C $Root push -u origin main --tags
    if ($LASTEXITCODE -ne 0) { throw "git push failed with exit code $LASTEXITCODE" }
}

if ($Launch) {
    Write-Host "`nLaunching GlassClean..." -ForegroundColor Cyan
    Start-Process -FilePath $LaunchTarget
}

Write-Host "`nDone!" -ForegroundColor Cyan
