$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$ManifestPath = Join-Path $RepoRoot "models\manifest.json"

if (-not (Test-Path $ManifestPath)) {
    Write-Error "Missing models\manifest.json"
    exit 1
}

$manifest = Get-Content -LiteralPath $ManifestPath -Raw | ConvertFrom-Json
$failed = $false
foreach ($entry in $manifest.files) {
    $full = Join-Path $RepoRoot ($entry.path -replace '/', '\')
    if (-not (Test-Path -LiteralPath $full)) {
        if ($entry.required) {
            Write-Host "[MISSING] $($entry.path)" -ForegroundColor Red
            $failed = $true
        } else {
            Write-Host "[SKIPPED] $($entry.path) (optional)" -ForegroundColor DarkGray
        }
        continue
    }
    if (-not [string]::IsNullOrWhiteSpace($entry.sha256)) {
        $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $full).Hash.ToLowerInvariant()
        if ($actual -ne $entry.sha256.ToLowerInvariant()) {
            Write-Host "[MISMATCH] $($entry.path) expected=$($entry.sha256) actual=$actual" -ForegroundColor Red
            $failed = $true
            continue
        }
    }
    $sz = (Get-Item -LiteralPath $full).Length
    if ($entry.size_bytes -gt 0 -and $sz -ne $entry.size_bytes) {
        Write-Host "[SIZE ERR] $($entry.path) expected=$($entry.size_bytes) actual=$sz" -ForegroundColor Red
        $failed = $true
        continue
    }
    Write-Host "[OK] $($entry.path) ($sz bytes)" -ForegroundColor Green
}

if ($failed) {
    Write-Host "`nBundle verification FAILED." -ForegroundColor Red
    exit 1
}
Write-Host "`nBundle verification PASSED (100% ready for offline use)." -ForegroundColor Green
