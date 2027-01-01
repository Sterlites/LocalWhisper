param(
    [Parameter(Mandatory=$true)][string]$ExePath,
    [Parameter(Mandatory=$true)][string]$Version,
    [string]$IdentityName = 'Sterlites.LocalWhisper',
    [string]$Publisher    = 'CN=Sterlites',
    [string]$OutPath      = 'dist/LocalWhisper.msix'
)
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$stage    = Join-Path $repoRoot 'dist-msix'
New-Item -ItemType Directory -Force -Path (Join-Path $stage 'Assets') | Out-Null
Copy-Item -Force $ExePath (Join-Path $stage 'LocalWhisper.exe')
Copy-Item -Force (Join-Path $PSScriptRoot 'Assets\*') (Join-Path $stage 'Assets\')

$msixVer  = if ($Version -match '^\d+\.\d+\.\d+\.\d+$') { $Version } else { "$($Version.TrimStart('v')).0" }
$manifest = Get-Content -Raw (Join-Path $PSScriptRoot 'AppxManifest.xml')
$manifest = $manifest.Replace('__MSIX_IDENTITY_NAME__', $IdentityName)
$manifest = $manifest.Replace('__MSIX_PUBLISHER__', $Publisher)
$manifest = $manifest.Replace('__MSIX_VERSION__', $msixVer)
Set-Content -Path (Join-Path $stage 'AppxManifest.xml') -Value $manifest -Encoding UTF8

$makeappx = Get-ChildItem -Path 'C:\Program Files (x86)\Windows Kits\10\bin' -Filter 'makeappx.exe' -Recurse |
    Where-Object { $_.FullName -match '\\x64\\makeappx\.exe$' } |
    Sort-Object FullName -Descending |
    Select-Object -First 1
if (-not $makeappx) { throw 'makeappx.exe not found in Windows Kits.' }

$outDir = Split-Path -Parent $OutPath
if ($outDir) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
& $makeappx.FullName pack /d $stage /p $OutPath /o
if ($LASTEXITCODE -ne 0) { throw "makeappx pack failed with exit code $LASTEXITCODE" }
Write-Host "MSIX packaged: $OutPath (version=$msixVer)"
