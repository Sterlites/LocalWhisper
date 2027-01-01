<#
.SYNOPSIS
    One-line zero-install setup for LocalWhisper (Windows 10/11 x64).
    Downloads the latest LocalWhisper.exe from GitHub Releases without browser
    Mark-of-the-Web, verifies its SHA-256 checksum via built-in .NET, creates a
    Start Menu shortcut, and launches LocalWhisper immediately.
.EXAMPLE
    irm https://raw.githubusercontent.com/Sterlites/LocalWhisper/main/install.ps1 | iex
#>
$ErrorActionPreference = 'Stop'

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 -bor [Net.SecurityProtocolType]::Tls13
} catch {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
}

$repo          = 'Sterlites/LocalWhisper'
$allowedPrefix = "https://github.com/$repo/releases/download/"
$installDir    = Join-Path $env:LOCALAPPDATA 'LocalWhisper'
$exePath       = Join-Path $installDir 'LocalWhisper.exe'
$newPath       = Join-Path $installDir 'LocalWhisper.exe.new'
$bakPath       = Join-Path $installDir 'LocalWhisper.exe.bak'
$shaPath       = Join-Path $installDir 'LocalWhisper.exe.sha256.tmp'
$headers       = @{ 'User-Agent' = 'LocalWhisper-Installer/1.0' }

Write-Host ''
Write-Host '  LocalWhisper — 100% Offline Voice Dictation for Windows' -ForegroundColor Cyan
Write-Host '  -------------------------------------------------------' -ForegroundColor DarkGray

# 1. Fetch latest release metadata
Write-Host '  [1/4] Checking latest GitHub Release...' -ForegroundColor Gray
$rel = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases/latest" -Headers $headers -TimeoutSec 30
$tag = [string]$rel.tag_name
$exeAsset = $rel.assets | Where-Object { $_.name -eq 'LocalWhisper.exe' } | Select-Object -First 1
$shaAsset = $rel.assets | Where-Object { $_.name -eq 'LocalWhisper.exe.sha256' } | Select-Object -First 1
if (-not $exeAsset -or -not $shaAsset) {
    throw "Release $tag is missing LocalWhisper.exe or its SHA-256 checksum."
}

$exeUrl = [string]$exeAsset.browser_download_url
$shaUrl = [string]$shaAsset.browser_download_url
if (-not $exeUrl.StartsWith($allowedPrefix) -or -not $shaUrl.StartsWith($allowedPrefix)) {
    throw "Refused unexpected download URL outside $repo Releases."
}

New-Item -ItemType Directory -Force -Path $installDir | Out-Null

# 2. Download binary + checksum
$sizeMb = [Math]::Round($exeAsset.size / 1MB, 1)
Write-Host "  [2/4] Downloading LocalWhisper $tag ($sizeMb MB)..." -ForegroundColor Gray
Invoke-WebRequest -Uri $shaUrl -OutFile $shaPath -Headers $headers -UseBasicParsing -TimeoutSec 30
Invoke-WebRequest -Uri $exeUrl -OutFile $newPath -Headers $headers -UseBasicParsing -TimeoutSec 300

# 3. Verify SHA-256 via built-in .NET CLR (no Get-FileHash / module dependency)
Write-Host '  [3/4] Verifying cryptographic SHA-256 checksum...' -ForegroundColor Gray
$expectedHash = ((Get-Content -Path $shaPath -Raw).Trim() -split '\s+')[0].Trim().ToUpperInvariant()
$sha256 = [System.Security.Cryptography.SHA256]::Create()
try {
    $fs = [System.IO.File]::OpenRead($newPath)
    try {
        $hashBytes = $sha256.ComputeHash($fs)
    } finally {
        $fs.Dispose()
    }
} finally {
    $sha256.Dispose()
}
$actualHash = ([System.BitConverter]::ToString($hashBytes) -replace '-', '').ToUpperInvariant()
Remove-Item -Force -ErrorAction SilentlyContinue $shaPath

if ([string]::IsNullOrWhiteSpace($expectedHash) -or $actualHash -ne $expectedHash) {
    Remove-Item -Force -ErrorAction SilentlyContinue $newPath
    throw "SHA-256 mismatch! Expected $expectedHash, got $actualHash."
}
Write-Host "        SHA-256 verified ($($actualHash.Substring(0, 12))...)" -ForegroundColor Green

# 4. Stop any running instance, install atomically, add Start Menu shortcut, launch
Write-Host '  [4/4] Installing & creating Start Menu shortcut...' -ForegroundColor Gray
Get-Process -Name 'LocalWhisper' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 600

if (Test-Path $exePath) {
    Remove-Item -Force -ErrorAction SilentlyContinue $bakPath
    Move-Item -Path $exePath -Destination $bakPath -Force
}
try {
    Move-Item -Path $newPath -Destination $exePath -Force
    Remove-Item -Force -ErrorAction SilentlyContinue $bakPath
} catch {
    if (Test-Path $bakPath) {
        Move-Item -Path $bakPath -Destination $exePath -Force -ErrorAction SilentlyContinue
    }
    throw
}

# Create Start Menu shortcut for Windows Search launch
try {
    $startMenuDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    $lnkPath      = Join-Path $startMenuDir 'LocalWhisper.lnk'
    $wsh          = New-Object -ComObject WScript.Shell
    $sc           = $wsh.CreateShortcut($lnkPath)
    $sc.TargetPath       = $exePath
    $sc.WorkingDirectory = $installDir
    $sc.Description      = 'LocalWhisper — 100% Offline Voice Dictation (Win+D)'
    $sc.Save()
} catch {
    Write-Host "        (Skipped Start Menu shortcut: $($_.Exception.Message))" -ForegroundColor DarkYellow
}

Write-Host ''
Write-Host "  Installed LocalWhisper $tag -> $exePath" -ForegroundColor Green
Write-Host '  Launching LocalWhisper now (default hotkey: Win+D)...' -ForegroundColor Cyan
Write-Host ''
Start-Process -FilePath $exePath -WorkingDirectory $installDir
