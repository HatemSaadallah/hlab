# Build hlab in release mode and install it for the current user (no administrator needed):
#   binaries            %LOCALAPPDATA%\hlab\hlab.exe, %LOCALAPPDATA%\hlab\hlab-desktop.exe
#   icon                %LOCALAPPDATA%\hlab\hlab.ico
#   Start Menu shortcut %APPDATA%\Microsoft\Windows\Start Menu\Programs\hlab.lnk
#   user PATH           adds %LOCALAPPDATA%\hlab
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\install-windows.ps1 -Uninstall
#
# Build dependencies: Rust (MSVC toolchain with Visual Studio C++ Build Tools) and Node.js 20+.
param(
    [switch]$Uninstall,
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "hlab")
)

$ErrorActionPreference = "Stop"

$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$shortcutPath = Join-Path $startMenuDir "hlab.lnk"

function Normalize-PathEntry {
    param([string]$Entry)
    return $Entry.Trim().TrimEnd('\', '/').ToLowerInvariant()
}

function Broadcast-EnvironmentChange {
    try {
        Add-Type -Namespace Win32 -Name NativeMethods -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Auto)]
public static extern IntPtr SendMessageTimeout(
    IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam,
    uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@ -ErrorAction SilentlyContinue | Out-Null
        $result = [UIntPtr]::Zero
        [Win32.NativeMethods]::SendMessageTimeout(
            [IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, "Environment",
            0x0002, 500, [ref]$result
        ) | Out-Null
    } catch {
        # Best-effort broadcast; new terminals will still pick up the updated user PATH.
    }
}

function Add-ToUserPath {
    param([string]$Dir)
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = @()
    if ($current) {
        $entries = $current.Split(';') | Where-Object { $_.Trim() -ne "" }
    }
    $needle = Normalize-PathEntry $Dir
    foreach ($entry in $entries) {
        if ((Normalize-PathEntry $entry) -eq $needle) {
            return $false
        }
    }
    $updated = ($entries + $Dir) -join ';'
    [Environment]::SetEnvironmentVariable("Path", $updated, "User")
    Broadcast-EnvironmentChange
    return $true
}

function Remove-FromUserPath {
    param([string]$Dir)
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not $current) {
        return $false
    }
    $needle = Normalize-PathEntry $Dir
    $entries = $current.Split(';') | Where-Object { $_.Trim() -ne "" }
    $kept = @($entries | Where-Object { (Normalize-PathEntry $_) -ne $needle })
    if ($kept.Count -eq $entries.Count) {
        return $false
    }
    [Environment]::SetEnvironmentVariable("Path", ($kept -join ';'), "User")
    Broadcast-EnvironmentChange
    return $true
}

function Require-Command {
    param([string]$Name, [string]$Hint)
    if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) {
        throw "$Name was not found on PATH. $Hint"
    }
}

if ($Uninstall) {
    foreach ($file in @("hlab.exe", "hlab-desktop.exe", "hlab.ico")) {
        $path = Join-Path $InstallDir $file
        if (Test-Path $path) {
            Remove-Item -Force $path
        }
    }
    if ((Test-Path $InstallDir) -and (@(Get-ChildItem -Force $InstallDir).Count -eq 0)) {
        Remove-Item -Force $InstallDir
    }
    if (Test-Path $shortcutPath) {
        Remove-Item -Force $shortcutPath
    }
    Remove-FromUserPath $InstallDir | Out-Null
    Write-Host "hlab uninstalled."
    exit 0
}

Require-Command "npm" "Install Node.js 20+ from https://nodejs.org/."
Require-Command "cargo" "Install Rust (with Visual Studio C++ Build Tools) from https://rustup.rs/."

Push-Location $repo
try {
    if (-not (Test-Path "crates\hlab-desktop\ui\node_modules")) {
        npm --prefix crates/hlab-desktop/ui ci
        if ($LASTEXITCODE -ne 0) { throw "npm ci failed" }
    }

    npm --prefix crates/hlab-desktop/ui run build
    if ($LASTEXITCODE -ne 0) { throw "UI build failed" }

    $prevIncremental = $env:CARGO_INCREMENTAL
    $env:CARGO_INCREMENTAL = "0"
    try {
        cargo build --release --locked -p hlab-cli -p hlab-desktop --features hlab-desktop/custom-protocol
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    } finally {
        if ($null -eq $prevIncremental) {
            Remove-Item Env:CARGO_INCREMENTAL -ErrorAction SilentlyContinue
        } else {
            $env:CARGO_INCREMENTAL = $prevIncremental
        }
    }

    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo "target" }
    $releaseDir = Join-Path $target "release"

    New-Item -ItemType Directory -Force $InstallDir | Out-Null
    Copy-Item (Join-Path $releaseDir "hlab.exe") (Join-Path $InstallDir "hlab.exe") -Force
    Copy-Item (Join-Path $releaseDir "hlab-desktop.exe") (Join-Path $InstallDir "hlab-desktop.exe") -Force
    Copy-Item (Join-Path $repo "assets\brand\hlab.ico") (Join-Path $InstallDir "hlab.ico") -Force

    New-Item -ItemType Directory -Force $startMenuDir | Out-Null
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = Join-Path $InstallDir "hlab-desktop.exe"
    $shortcut.WorkingDirectory = $InstallDir
    $shortcut.IconLocation = (Join-Path $InstallDir "hlab.ico")
    $shortcut.Description = "Run coding agents on AI research: plan, run, check and present"
    $shortcut.Save()

    $pathAdded = Add-ToUserPath $InstallDir

    Write-Host "Installed hlab into $InstallDir."
    Write-Host "Start Menu shortcut: $shortcutPath"
    if ($pathAdded) {
        Write-Host "Added $InstallDir to your user PATH. Open a new terminal to run hlab and hlab-desktop."
    }
} finally {
    Pop-Location
}
