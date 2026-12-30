param(
    [string]$ProcessName = "LocalWhisper",
    [int]$DurationSec = 10
)

$ErrorActionPreference = "Stop"
Write-Host "Monitoring '$ProcessName' for any outbound non-loopback network connections ($DurationSec s)..."
$violations = @()
$deadline = (Get-Date).AddSeconds($DurationSec)

while ((Get-Date) -lt $deadline) {
    $procs = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue
    if ($procs) {
        $pids = $procs.Id
        $tcp = Get-NetTCPConnection -ErrorAction SilentlyContinue | Where-Object {
            ($pids -contains $_.OwningProcess) -and
            ($_.RemoteAddress -notin @("127.0.0.1", "::1", "0.0.0.0", "::"))
        }
        $udp = Get-NetUDPEndpoint -ErrorAction SilentlyContinue | Where-Object {
            ($pids -contains $_.OwningProcess) -and
            ($_.LocalAddress -notin @("127.0.0.1", "::1", "0.0.0.0", "::"))
        }
        foreach ($c in $tcp) { $violations += "TCP $($c.LocalAddress):$($c.LocalPort) -> $($c.RemoteAddress):$($c.RemotePort) ($($c.State))" }
        foreach ($u in $udp) { $violations += "UDP $($u.LocalAddress):$($u.LocalPort)" }
    }
    Start-Sleep -Milliseconds 500
}

if ($violations.Count -gt 0) {
    Write-Host "`nAIR-GAP VIOLATION DETECTED:" -ForegroundColor Red
    $violations | Sort-Object -Unique | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }
    exit 1
}

Write-Host "`nAIR-GAP PASSED: 0 outbound non-loopback connections observed." -ForegroundColor Green
