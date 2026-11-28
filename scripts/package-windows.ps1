# Build rlab on Windows and package it as an installer (Inno Setup) and a portable zip:
#   pwsh scripts/package-windows.ps1 [-Version 0.1.0]
param([string]$Version = "")
$ErrorActionPreference = "Stop"

$repo = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $repo
if (-not $Version) {
    $Version = (Select-String -Path "crates/rlab-desktop/Cargo.toml" -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
}

if (-not (Test-Path "crates/rlab-desktop/ui/node_modules")) {
    npm --prefix crates/rlab-desktop/ui ci
    if ($LASTEXITCODE -ne 0) { throw "npm ci failed" }
}
npm --prefix crates/rlab-desktop/ui run build
if ($LASTEXITCODE -ne 0) { throw "npm run build failed" }

cargo build --release --locked -p rlab-cli -p rlab-desktop --features rlab-desktop/custom-protocol
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$dist = Join-Path $repo "dist"
$stage = Join-Path $dist "rlab-$Version-windows-x86_64"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item "target/release/rlab-desktop.exe", "target/release/rlab.exe", "LICENSE" $stage

Compress-Archive -Path "$stage/*" -DestinationPath "$stage.zip" -Force

$iscc = Get-Command iscc -ErrorAction SilentlyContinue
if (-not $iscc) { $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" }
& $iscc "/DVersion=$Version" "/DSourceDir=$stage" "packaging/windows/rlab.iss"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed" }
Get-ChildItem $dist
