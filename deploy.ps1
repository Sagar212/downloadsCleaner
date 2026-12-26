param(
    [string]$DeployTo = "",
    [ValidateSet("patch", "minor", "major")]
    [string]$Bump = "patch",
    [switch]$NoBump,
    [switch]$NoSign,
    [switch]$Launch,
    [switch]$SkipTests,
    [switch]$Offline,
    [switch]$Push
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $Root

$CargoPath = Join-Path $Root "Cargo.toml"
$CargoToml = Get-Content -LiteralPath $CargoPath -Raw

if ($CargoToml -notmatch 'version\s*=\s*"(\d+)\.(\d+)\.(\d+)"') {
    throw "Could not parse semantic version from Cargo.toml"
}

[int]$Major = $Matches[1]
[int]$Minor = $Matches[2]
[int]$Patch = $Matches[3]
$OldVersion = "$Major.$Minor.$Patch"

if (-not $NoBump) {
    switch ($Bump) {
        "major" { $Major++; $Minor = 0; $Patch = 0 }
        "minor" { $Minor++; $Patch = 0 }
        "patch" { $Patch++ }
    }
    $Version = "$Major.$Minor.$Patch"
    $UpdatedToml = [regex]::Replace(
        $CargoToml,
        '(?m)^version\s*=\s*"\d+\.\d+\.\d+"',
        "version = `"$Version`"",
        1
    )
    Set-Content -LiteralPath $CargoPath -Value $UpdatedToml -NoNewline
    Write-Host "Auto-incremented release version: $OldVersion -> $Version" -ForegroundColor Magenta
} else {
    $Version = $OldVersion
}

Write-Host "=== BeeCleaner v$Version Automated Build, Sign & Deploy ===" -ForegroundColor Cyan

$CargoFlags = @()
if ($Offline) { $CargoFlags += "--offline" }

if (-not $SkipTests) {
    Write-Host "`n[1/5] Running unit tests..." -ForegroundColor Yellow
    cargo test @CargoFlags
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed with exit code $LASTEXITCODE" }
} else {
    Write-Host "`n[1/5] Skipping tests (-SkipTests)." -ForegroundColor DarkGray
}

Write-Host "`n[2/5] Building release binary (with embedded icon & PE version $Version)..." -ForegroundColor Yellow
cargo build --release @CargoFlags
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed with exit code $LASTEXITCODE" }

$ExeSource = Join-Path $Root "target\release\BeeCleaner.exe"
if (-not (Test-Path -LiteralPath $ExeSource)) {
    throw "Release binary not found at $ExeSource"
}

$DistRoot = Join-Path $Root "dist"
New-Item -ItemType Directory -Force -Path $DistRoot | Out-Null

if (-not $NoSign) {
    Write-Host "`n[3/5] Signing BeeCleaner.exe with Authenticode certificate..." -ForegroundColor Yellow
    $Cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
        Where-Object { $_.Subject -eq "CN=BeeCleaner" -and $_.NotAfter -gt (Get-Date) } |
        Select-Object -First 1

    if (-not $Cert) {
        Write-Host "Creating self-signed Authenticode certificate (CN=BeeCleaner)..." -ForegroundColor DarkCyan
        $Cert = New-SelfSignedCertificate `
            -Type CodeSigningCert `
            -Subject "CN=BeeCleaner" `
            -FriendlyName "BeeCleaner Release Signing" `
            -KeyExportPolicy Exportable `
            -CertStoreLocation "Cert:\CurrentUser\My" `
            -NotAfter (Get-Date).AddYears(5)
    }

    $CerPath = Join-Path $DistRoot "BeeCleaner-CodeSigning.cer"
    Export-Certificate -Cert $Cert -FilePath $CerPath -Force | Out-Null

    $Sig = Set-AuthenticodeSignature -FilePath $ExeSource -Certificate $Cert -HashAlgorithm SHA256
    if (-not $Sig.SignerCertificate -or $Sig.Status -in @("NotSigned", "HashMismatch")) {
        throw "Failed to sign BeeCleaner.exe (Status: $($Sig.Status) - $($Sig.StatusMessage))"
    }
    Write-Host "Signed BeeCleaner.exe (Subject: $($Sig.SignerCertificate.Subject), Thumbprint: $($Sig.SignerCertificate.Thumbprint))" -ForegroundColor Green
} else {
    Write-Host "`n[3/5] Skipping code signing (-NoSign)." -ForegroundColor DarkGray
}

Write-Host "`n[4/5] Packaging dist bundle..." -ForegroundColor Yellow
$ReleaseName = "BeeCleaner-v$Version-win64"
$StageDir = Join-Path $DistRoot $ReleaseName
$ZipPath = Join-Path $DistRoot "$ReleaseName.zip"

if (Test-Path -LiteralPath $StageDir) { Remove-Item -LiteralPath $StageDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item -LiteralPath $ExeSource -Destination (Join-Path $StageDir "BeeCleaner.exe") -Force
Copy-Item -LiteralPath (Join-Path $Root "README.md") -Destination (Join-Path $StageDir "README.md") -Force
if (Test-Path -LiteralPath (Join-Path $Root "assets\beecleaner.ico")) {
    Copy-Item -LiteralPath (Join-Path $Root "assets\beecleaner.ico") -Destination (Join-Path $StageDir "beecleaner.ico") -Force
}

if (Test-Path -LiteralPath $ZipPath) { Remove-Item -LiteralPath $ZipPath -Force }
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -Force

$SizeMB = [math]::Round((Get-Item -LiteralPath $ExeSource).Length / 1MB, 2)
Write-Host "Packaged: $ZipPath (exe size: $SizeMB MB)" -ForegroundColor Green

Write-Host "`n[5/5] Deploying..." -ForegroundColor Yellow
if ($DeployTo -ne "") {
    if (-not (Test-Path -LiteralPath $DeployTo)) {
        New-Item -ItemType Directory -Force -Path $DeployTo | Out-Null
    }
    $DeployedExe = Join-Path $DeployTo "BeeCleaner.exe"
    Copy-Item -LiteralPath $ExeSource -Destination $DeployedExe -Force
    Write-Host "Deployed to: $DeployedExe" -ForegroundColor Green
    $LaunchTarget = $DeployedExe
} else {
    Write-Host "Binary ready in: $StageDir\BeeCleaner.exe" -ForegroundColor Green
    $LaunchTarget = Join-Path $StageDir "BeeCleaner.exe"
}

if ($Push) {
    Write-Host "`nTagging v$Version and pushing to origin..." -ForegroundColor Yellow
    git -C $Root add Cargo.toml
    git -C $Root commit -m "chore(release): bump BeeCleaner to v$Version"
    git -C $Root tag -f "v$Version"
    git -C $Root push -u origin main --tags
    if ($LASTEXITCODE -ne 0) { throw "git push failed with exit code $LASTEXITCODE" }
}

if ($Launch) {
    Write-Host "`nLaunching BeeCleaner v$Version..." -ForegroundColor Cyan
    Start-Process -FilePath $LaunchTarget
}

Write-Host "`nDone!" -ForegroundColor Cyan
