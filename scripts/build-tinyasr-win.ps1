param(
    [string]$UpstreamRepo = "https://github.com/dkaraush/tinyasr.git",
    [string]$CommitSha = "c2e03f26442ab2e4b9e14c3919a85eede2f86d84"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$WorkDir = Join-Path $RepoRoot "_tmp\tinyasr-build"
$OutDir = Join-Path $RepoRoot "native\win-x64"
$IncludeOut = Join-Path $OutDir "include"
$ManifestPath = Join-Path $RepoRoot "models\manifest.json"

New-Item -ItemType Directory -Force -Path $WorkDir, $IncludeOut | Out-Null

$SrcDir = Join-Path $WorkDir "tinyasr"
if (Test-Path $SrcDir) { Remove-Item -Recurse -Force $SrcDir }

Write-Host "Fetching $UpstreamRepo @ $CommitSha ..."
git init $SrcDir | Out-Null
git -C $SrcDir remote add origin $UpstreamRepo
git -C $SrcDir fetch --depth 1 origin $CommitSha
git -C $SrcDir checkout --detach FETCH_HEAD

# Enable cdylib alongside rlib/staticlib so Cargo produces tinyasr.dll.
$CargoToml = Join-Path $SrcDir "Cargo.toml"
$content = Get-Content -LiteralPath $CargoToml -Raw
$patched = $content -replace 'crate-type\s*=\s*\["rlib",\s*"staticlib"\]', 'crate-type = ["rlib", "staticlib", "cdylib"]'
if ($patched -eq $content) {
    throw "Failed to patch crate-type in upstream Cargo.toml; inspect manually."
}
Set-Content -LiteralPath $CargoToml -Value $patched -NoNewline -Encoding UTF8

# Statically link MSVC CRT (/MT) so users do not need VC++ Redistributable installed.
$env:RUSTFLAGS = "-C target-feature=+crt-static"
Push-Location $SrcDir
try {
    cargo build --release --features c-api --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

$DllSrc = Join-Path $SrcDir "target\x86_64-pc-windows-msvc\release\tinyasr.dll"
if (-not (Test-Path $DllSrc)) { throw "Expected DLL not found at $DllSrc" }

Copy-Item -Force -LiteralPath $DllSrc -Destination (Join-Path $OutDir "tinyasr.dll")
Copy-Item -Force -LiteralPath (Join-Path $SrcDir "include\tinyasr.h") -Destination (Join-Path $IncludeOut "tinyasr.h")
Copy-Item -Force -LiteralPath (Join-Path $SrcDir "include\tinylid.h") -Destination (Join-Path $IncludeOut "tinylid.h")

$DllOut = Join-Path $OutDir "tinyasr.dll"
$Hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $DllOut).Hash.ToLowerInvariant()
$Size = (Get-Item -LiteralPath $DllOut).Length
$RustVer = (rustc --version).Trim()
$BuiltAt = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")

@"
upstream_repo=$UpstreamRepo
upstream_commit=$CommitSha
target=x86_64-pc-windows-msvc
rustflags=-C target-feature=+crt-static
features=c-api
rustc=$RustVer
built_at_utc=$BuiltAt
dll_size_bytes=$Size
dll_sha256=$Hash
"@ | Set-Content -LiteralPath (Join-Path $OutDir "BUILD_INFO.txt") -Encoding UTF8

# Update models/manifest.json entry for native/win-x64/tinyasr.dll
if (Test-Path $ManifestPath) {
    $manifest = Get-Content -LiteralPath $ManifestPath -Raw | ConvertFrom-Json
    $manifest.upstream_commit = $CommitSha
    $updated = $false
    foreach ($f in $manifest.files) {
        if ($f.path -eq "native/win-x64/tinyasr.dll") {
            $f.sha256 = $Hash
            $f.size_bytes = $Size
            $updated = $true
        }
    }
    if (-not $updated) {
        $manifest.files += [pscustomobject]@{
            path = "native/win-x64/tinyasr.dll"
            sha256 = $Hash
            size_bytes = $Size
            required = $true
            role = "native_runtime_win_x64"
        }
    }
    ($manifest | ConvertTo-Json -Depth 6) + "`n" | Set-Content -LiteralPath $ManifestPath -NoNewline -Encoding UTF8
}

Remove-Item -Recurse -Force $WorkDir
Write-Host "Built tinyasr.dll ($Size bytes, sha256=$Hash)"
