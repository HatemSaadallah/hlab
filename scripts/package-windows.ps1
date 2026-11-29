# Build rlab on Windows: the setup program (Tauri's NSIS installer, which the updater can
# run silently) with its update signature, and a portable zip:
#   pwsh scripts/package-windows.ps1 [-Version 0.1.0]
# Writes dist/rlab-<version>-windows-x86_64-setup.exe (+ .sig) and
# dist/rlab-<version>-windows-x86_64.zip. Signing needs TAURI_SIGNING_PRIVATE_KEY and
# TAURI_SIGNING_PRIVATE_KEY_PASSWORD; the release workflow sets them from its secrets.
param([string]$Version = "")
$ErrorActionPreference = "Stop"

$repo = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $repo
if (-not $Version) {
    $Version = (Select-String -Path "crates/rlab-desktop/Cargo.toml" -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
}
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo "target" }

if (-not (Test-Path "crates/rlab-desktop/ui/node_modules")) {
    npm --prefix crates/rlab-desktop/ui ci
    if ($LASTEXITCODE -ne 0) { throw "npm ci failed" }
}

cargo build --release --locked -p rlab-cli
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

# Tauri bundles binaries/rlab-<target triple>.exe next to rlab-desktop.exe.
$triple = (rustc -vV | Select-String '^host: (.*)').Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force "crates/rlab-desktop/binaries" | Out-Null
Copy-Item (Join-Path $target "release/rlab.exe") "crates/rlab-desktop/binaries/rlab-$triple.exe" -Force

$bundle = Join-Path $target "release/bundle/nsis"
Remove-Item -Recurse -Force $bundle -ErrorAction SilentlyContinue
Push-Location "crates/rlab-desktop"
try {
    & ./ui/node_modules/.bin/tauri.cmd build --ci --bundles nsis --config tauri.release.conf.json --features custom-protocol -- --locked
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed" }
} finally {
    Pop-Location
}

$dist = Join-Path $repo "dist"
New-Item -ItemType Directory -Force $dist | Out-Null
$setup = @(Get-ChildItem $bundle -Filter "rlab_*-setup.exe")
if ($setup.Count -ne 1) { throw "Expected one setup program in $bundle, found $($setup.Count)" }
$out = Join-Path $dist "rlab-$Version-windows-x86_64-setup.exe"
Copy-Item $setup[0].FullName $out -Force
Copy-Item "$($setup[0].FullName).sig" "$out.sig" -Force

# The portable zip: the same two programs, unpacked anywhere. It cannot update itself;
# rlab links to the download page instead.
$stage = Join-Path $dist "rlab-$Version-windows-x86_64"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item (Join-Path $target "release/rlab-desktop.exe"), (Join-Path $target "release/rlab.exe"), "LICENSE" $stage
Compress-Archive -Path "$stage/*" -DestinationPath "$stage.zip" -Force
Remove-Item -Recurse -Force $stage
Get-ChildItem $dist
