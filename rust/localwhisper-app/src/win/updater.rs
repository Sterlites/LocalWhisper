use crate::embedded;
use crate::win::AppState;
use std::fs;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Out-of-process PowerShell self-updater with a live Apple-grade Glassmorphism progress UI.
/// Keeps LocalWhisper.exe 100% air-gapped (0 networking crates, 0 networking DLL imports,
/// 0 background traffic) while showing every in-between update state transparently:
///   1. Checking GitHub Releases
///   2. Streaming download with live MB / % / MB/s progress bar
///   3. Cryptographic SHA-256 verification
///   4. Atomic rollback-safe binary swap
///   5. Relaunch with --just-updated handoff & health verification
const UPDATER_PS1: &str = r#"param(
    [Parameter(Mandatory=$true)][int]$CurrentPid,
    [Parameter(Mandatory=$true)][string]$ExePath,
    [Parameter(Mandatory=$true)][string]$CurrentVersion,
    [Parameter(Mandatory=$true)][string]$CurrentBuild,
    [Parameter(Mandatory=$true)][string]$LogPath
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

# Enable Windows 11 native rounded corners, dark immersive chrome, and Acrylic backdrop blur
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class GlassDwm {
    [DllImport("dwmapi.dll")]
    public static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int val, int size);
    public static void Apply(IntPtr hwnd) {
        try {
            int dark = 1;
            DwmSetWindowAttribute(hwnd, 20, ref dark, 4);
            int round = 2; // DWMWCP_ROUND
            DwmSetWindowAttribute(hwnd, 33, ref round, 4);
            int acrylic = 3; // DWMSBT_TRANSIENTWINDOW
            DwmSetWindowAttribute(hwnd, 38, ref acrylic, 4);
        } catch {}
    }
}
"@ -ErrorAction SilentlyContinue

function Write-Log([string]$msg) {
    try {
        $ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
        Add-Content -Path $LogPath -Value "$ts | $msg" -Encoding UTF8
    } catch {}
}

function Parse-SemVer([string]$v) {
    $clean = ($v -replace '^[vV]', '').Split('-')[0].Split('+')[0]
    try { return [version]$clean } catch { return [version]'0.0.0' }
}

function New-RoundPath([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $gp = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = [Math]::Min($r * 2, [Math]::Min($w, $h))
    $gp.AddArc($x, $y, $d, $d, 180, 90)
    $gp.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $gp.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $gp.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $gp.CloseFigure()
    return $gp
}

# Live shared UI state
$script:ui = @{
    Title      = 'LocalWhisper Updater'
    Subtitle   = "Current: v$CurrentVersion (Build #$CurrentBuild)"
    Badge      = 'SHA-256 Verified'
    Headline   = 'Checking GitHub Releases…'
    Detail     = 'Connecting read-only to Sterlites/LocalWhisper…'
    Step       = 1          # 1..5 active step, 6 = all done
    Progress   = 0.08       # 0.0 .. 1.0
    Tone       = 'sky'      # sky | emerald | amber | red
    Done       = $false
    CanClose   = $false
    DragDown   = $false
    DragOffset = [System.Drawing.Point]::Empty
}

$script:steps = @(
    '1. Check GitHub Releases (Sterlites/LocalWhisper)',
    '2. Download latest LocalWhisper.exe',
    '3. Verify cryptographic SHA-256 checksum',
    '4. Atomic binary swap (rollback backup active)',
    '5. Relaunch & verify startup health'
)

# Double-buffered custom glass Form
Add-Type -TypeDefinition @"
using System.Windows.Forms;
public class GlassForm : Form {
    public GlassForm() {
        this.DoubleBuffered = true;
        this.SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer, true);
    }
}
"@ -ReferencedAssemblies System.Windows.Forms

$form = New-Object GlassForm
$form.FormBorderStyle = 'None'
$form.StartPosition = 'CenterScreen'
$form.Size = New-Object System.Drawing.Size(464, 308)
$form.TopMost = $true
$form.ShowInTaskbar = $true
$form.Text = 'LocalWhisper Updater'
$form.Opacity = 0.96
$form.BackColor = [System.Drawing.Color]::FromArgb(14, 17, 24)

# Close button (visible on completion or error)
$closeBtn = New-Object System.Windows.Forms.Button
$closeBtn.Text = 'Close'
$closeBtn.Size = New-Object System.Drawing.Size(88, 30)
$closeBtn.Location = New-Object System.Drawing.Point(356, 264)
$closeBtn.FlatStyle = 'Flat'
$closeBtn.FlatAppearance.BorderColor = [System.Drawing.Color]::FromArgb(72, 255, 255, 255)
$closeBtn.FlatAppearance.BorderSize = 1
$closeBtn.BackColor = [System.Drawing.Color]::FromArgb(30, 38, 52)
$closeBtn.ForeColor = [System.Drawing.Color]::FromArgb(241, 245, 249)
$closeBtn.Font = New-Object System.Drawing.Font('Segoe UI Semibold', 9)
$closeBtn.Visible = $false
$closeBtn.Cursor = [System.Windows.Forms.Cursors]::Hand
$closeBtn.Add_Click({ $form.Close() })
$form.Controls.Add($closeBtn)

$form.Add_Shown({
    [GlassDwm]::Apply($form.Handle)
    $form.Activate()
})

# Allow dragging the frameless glass card anywhere
$form.Add_MouseDown({
    param($s, $e)
    if ($e.Button -eq [System.Windows.Forms.MouseButtons]::Left) {
        $script:ui.DragDown = $true
        $script:ui.DragOffset = $e.Location
    }
})
$form.Add_MouseMove({
    param($s, $e)
    if ($script:ui.DragDown) {
        $pt = $form.PointToScreen($e.Location)
        $form.Location = New-Object System.Drawing.Point(($pt.X - $script:ui.DragOffset.X), ($pt.Y - $script:ui.DragOffset.Y))
    }
})
$form.Add_MouseUp({ $script:ui.DragDown = $false })

$form.Add_Paint({
    param($s, $e)
    $g = $e.Graphics
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
    $w = $form.ClientSize.Width
    $h = $form.ClientSize.Height

    $accent = switch ($script:ui.Tone) {
        'emerald' { [System.Drawing.Color]::FromArgb(16, 185, 129) }
        'amber'   { [System.Drawing.Color]::FromArgb(245, 158, 11) }
        'red'     { [System.Drawing.Color]::FromArgb(239, 68, 68) }
        default   { [System.Drawing.Color]::FromArgb(56, 189, 248) }
    }

    # Deep obsidian vertical gradient
    $bgRect = New-Object System.Drawing.Rectangle(0, 0, $w, $h)
    $bgBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        $bgRect,
        [System.Drawing.Color]::FromArgb(22, 26, 36),
        [System.Drawing.Color]::FromArgb(11, 13, 19),
        90
    )
    $g.FillRectangle($bgBrush, $bgRect)
    $bgBrush.Dispose()

    # Subtle ambient glow near top-left orb
    $glowPath = New-Object System.Drawing.Drawing2D.GraphicsPath
    $glowPath.AddEllipse(-30, -30, 180, 140)
    $glowBrush = New-Object System.Drawing.Drawing2D.PathGradientBrush($glowPath)
    $glowBrush.CenterColor = [System.Drawing.Color]::FromArgb(46, $accent.R, $accent.G, $accent.B)
    $glowBrush.SurroundColors = @([System.Drawing.Color]::FromArgb(0, $accent.R, $accent.G, $accent.B))
    $g.FillPath($glowBrush, $glowPath)
    $glowBrush.Dispose(); $glowPath.Dispose()

    # Top specular highlight + whisper-thin 1px rim
    $specPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(36, 255, 255, 255), 1)
    $g.DrawLine($specPen, 16, 1, $w - 16, 1)
    $specPen.Dispose()

    $rimPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(110, $accent.R, $accent.G, $accent.B), 1)
    $rimPath = New-RoundPath 0.5 0.5 ($w - 1) ($h - 1) 8
    $g.DrawPath($rimPen, $rimPath)
    $rimPen.Dispose(); $rimPath.Dispose()

    # Fonts
    $fTitle = New-Object System.Drawing.Font('Segoe UI Semibold', 12)
    $fSub   = New-Object System.Drawing.Font('Segoe UI', 8.5)
    $fHead  = New-Object System.Drawing.Font('Segoe UI Semibold', 10.5)
    $fStep  = New-Object System.Drawing.Font('Segoe UI', 9)
    $fStepB = New-Object System.Drawing.Font('Segoe UI Semibold', 9)
    $fBadge = New-Object System.Drawing.Font('Segoe UI Semibold', 8)

    # Glowing status orb
    $haloBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(60, $accent.R, $accent.G, $accent.B))
    $g.FillEllipse($haloBrush, 18, 19, 20, 20)
    $haloBrush.Dispose()
    $orbBrush = New-Object System.Drawing.SolidBrush($accent)
    $g.FillEllipse($orbBrush, 23, 24, 10, 10)
    $orbBrush.Dispose()

    # Header text
    $whiteBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(248, 250, 252))
    $mutedBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(156, 168, 188))
    $g.DrawString($script:ui.Title, $fTitle, $whiteBrush, 46, 14)
    $g.DrawString($script:ui.Subtitle, $fSub, $mutedBrush, 47, 36)

    # Top-right verified badge pill
    $bPath = New-RoundPath ($w - 134) 18 116 24 12
    $bFill = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(30, 16, 185, 129))
    $bPen  = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(105, 52, 211, 153), 1)
    $g.FillPath($bFill, $bPath); $g.DrawPath($bPen, $bPath)
    $bFill.Dispose(); $bPen.Dispose(); $bPath.Dispose()
    $sfC = New-Object System.Drawing.StringFormat
    $sfC.Alignment = 'Center'; $sfC.LineAlignment = 'Center'
    $emTxt = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(110, 231, 183))
    $g.DrawString($script:ui.Badge, $fBadge, $emTxt, (New-Object System.Drawing.RectangleF(($w - 134), 18, 116, 24)), $sfC)

    # Divider
    $divPen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(22, 255, 255, 255), 1)
    $g.DrawLine($divPen, 20, 60, $w - 20, 60)
    $divPen.Dispose()

    # Live headline + percentage
    $pct = [Math]::Round([Math]::Max(0.0, [Math]::Min(1.0, $script:ui.Progress)) * 100)
    $g.DrawString($script:ui.Headline, $fHead, $whiteBrush, 20, 69)
    $sfR = New-Object System.Drawing.StringFormat
    $sfR.Alignment = 'Far'
    $accBrush = New-Object System.Drawing.SolidBrush($accent)
    $g.DrawString("$pct%", $fBadge, $accBrush, (New-Object System.Drawing.RectangleF(($w - 86), 72, 66, 20)), $sfR)

    # Detail line
    $g.DrawString($script:ui.Detail, $fSub, $mutedBrush, (New-Object System.Drawing.RectangleF(20, 91, ($w - 40), 20)))

    # Smooth rounded gradient progress bar
    $barW = $w - 40
    $trkPath = New-RoundPath 20 116 $barW 8 4
    $trkBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(22, 255, 255, 255))
    $g.FillPath($trkBrush, $trkPath)
    $trkBrush.Dispose(); $trkPath.Dispose()

    $fw = [Math]::Max(8.0, $barW * [Math]::Max(0.02, [Math]::Min(1.0, $script:ui.Progress)))
    $fillPath = New-RoundPath 20 116 $fw 8 4
    $fillRect = New-Object System.Drawing.RectangleF(20, 116, $fw, 8)
    $fillBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        $fillRect,
        [System.Drawing.Color]::FromArgb(56, 189, 248),
        $accent,
        0
    )
    $g.FillPath($fillBrush, $fillPath)
    $fillBrush.Dispose(); $fillPath.Dispose()

    # Unified translucent macOS-style stepper card
    $cardPath = New-RoundPath 20 136 ($w - 40) 118 10
    $cardFill = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(14, 255, 255, 255))
    $cardPen  = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(26, 255, 255, 255), 1)
    $g.FillPath($cardFill, $cardPath); $g.DrawPath($cardPen, $cardPath)
    $cardFill.Dispose(); $cardPen.Dispose(); $cardPath.Dispose()

    $dimBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(100, 116, 139))
    for ($i = 0; $i -lt $script:steps.Count; $i++) {
        $stepNum = $i + 1
        $sy = 144 + $i * 21
        if ($script:ui.Step -gt $stepNum) {
            $g.DrawString([char]0x2713, $fStepB, $emTxt, 32, $sy)
            $g.DrawString($script:steps[$i], $fStep, $emTxt, 50, $sy)
        } elseif ($script:ui.Step -eq $stepNum) {
            $g.DrawString([char]0x25CF, $fStepB, $accBrush, 32, $sy)
            $g.DrawString($script:steps[$i], $fStepB, $whiteBrush, 50, $sy)
        } else {
            $g.DrawString([char]0x25CB, $fStep, $dimBrush, 32, $sy)
            $g.DrawString($script:steps[$i], $fStep, $dimBrush, 50, $sy)
        }
    }

    # Footer hint
    if (-not $script:ui.CanClose) {
        $g.DrawString('Zero audio or personal data is ever transmitted · Atomic rollback enabled', $fSub, $dimBrush, 20, 272)
    }

    $whiteBrush.Dispose(); $mutedBrush.Dispose(); $emTxt.Dispose(); $accBrush.Dispose(); $dimBrush.Dispose()
    $fTitle.Dispose(); $fSub.Dispose(); $fHead.Dispose(); $fStep.Dispose(); $fStepB.Dispose(); $fBadge.Dispose()
    $sfC.Dispose(); $sfR.Dispose()
})

function Update-UI([int]$step, [double]$prog, [string]$head, [string]$detail, [string]$tone = 'sky', [string]$sub = $null) {
    $script:ui.Step = $step
    $script:ui.Progress = $prog
    $script:ui.Headline = $head
    $script:ui.Detail = $detail
    $script:ui.Tone = $tone
    if ($sub) { $script:ui.Subtitle = $sub }
    $form.Invalidate()
    [System.Windows.Forms.Application]::DoEvents()
}

function Download-WithProgress([string]$url, [string]$destPath, [string]$tag) {
    $req = [System.Net.HttpWebRequest]::Create($url)
    $req.UserAgent = "LocalWhisper-Updater/$CurrentVersion"
    $req.Timeout = 30000
    $req.ReadWriteTimeout = 300000
    $resp = $req.GetResponse()
    try {
        $total = $resp.ContentLength
        $inStream = $resp.GetResponseStream()
        $outStream = [System.IO.File]::Create($destPath)
        try {
            $buf = New-Object byte[] 65536
            $readTotal = [long]0
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            $lastPaint = [long]0
            while (($n = $inStream.Read($buf, 0, $buf.Length)) -gt 0) {
                $outStream.Write($buf, 0, $n)
                $readTotal += $n
                if ($sw.ElapsedMilliseconds - $lastPaint -ge 80 -or ($total -gt 0 -and $readTotal -ge $total)) {
                    $lastPaint = $sw.ElapsedMilliseconds
                    $mb = $readTotal / 1MB
                    $sec = [Math]::Max(0.1, $sw.Elapsed.TotalSeconds)
                    $speed = $mb / $sec
                    if ($total -gt 0) {
                        $totMb = $total / 1MB
                        $frac = [Math]::Min(1.0, $readTotal / [double]$total)
                        $prog = 0.18 + $frac * 0.54
                        $pct = [Math]::Round($frac * 100)
                        Update-UI 2 $prog "Downloading LocalWhisper $tag…" ("{0:N1} / {1:N1} MB ({2}%) · {3:N1} MB/s" -f $mb, $totMb, $pct, $speed) 'sky'
                    } else {
                        Update-UI 2 0.45 "Downloading LocalWhisper $tag…" ("{0:N1} MB downloaded · {1:N1} MB/s" -f $mb, $speed) 'sky'
                    }
                }
            }
        } finally {
            $outStream.Dispose()
            $inStream.Dispose()
        }
    } finally {
        $resp.Dispose()
    }
}

$form.Show()
[System.Windows.Forms.Application]::DoEvents()

$newPath = "$ExePath.new"
$bakPath = "$ExePath.bak"
$shaTmp  = "$ExePath.sha256.tmp"

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Write-Log "UPDATE_CHECK current=v$CurrentVersion build=$CurrentBuild"
    Update-UI 1 0.10 'Checking GitHub Releases…' 'Querying Sterlites/LocalWhisper latest release metadata…' 'sky'

    $headers = @{
        'User-Agent' = "LocalWhisper-Updater/$CurrentVersion"
        'Accept'     = 'application/vnd.github+json'
    }
    $rel = Invoke-RestMethod -Uri 'https://api.github.com/repos/Sterlites/LocalWhisper/releases/latest' -Headers $headers -TimeoutSec 20
    $latestTag = [string]$rel.tag_name
    $curV = Parse-SemVer $CurrentVersion
    $latV = Parse-SemVer $latestTag

    if ($latV -le $curV) {
        Write-Log "UPDATE_UP_TO_DATE current=v$CurrentVersion latest=$latestTag"
        $script:ui.CanClose = $true
        $closeBtn.Visible = $true
        Update-UI 6 1.0 "You're Already Up to Date ($latestTag)" "Running v$CurrentVersion (Build #$CurrentBuild) — no update needed." 'emerald' "Latest: $latestTag · Up to Date"
        $endAt = (Get-Date).AddSeconds(4)
        while ($form.Visible -and (Get-Date) -lt $endAt) {
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 40
        }
        if ($form.Visible) { $form.Close() }
        exit 0
    }

    $exeAsset = $rel.assets | Where-Object { $_.name -eq 'LocalWhisper.exe' } | Select-Object -First 1
    $shaAsset = $rel.assets | Where-Object { $_.name -eq 'LocalWhisper.exe.sha256' } | Select-Object -First 1
    if (-not $exeAsset -or -not $shaAsset) {
        throw "Release $latestTag is missing LocalWhisper.exe or its SHA-256 checksum asset."
    }

    $allowedPrefix = 'https://github.com/Sterlites/LocalWhisper/releases/download/'
    $exeUrl = [string]$exeAsset.browser_download_url
    $shaUrl = [string]$shaAsset.browser_download_url
    if (-not $exeUrl.StartsWith($allowedPrefix) -or -not $shaUrl.StartsWith($allowedPrefix)) {
        Write-Log "UPDATE_ERR untrusted_download_url tag=$latestTag"
        throw 'Refused to download from an unexpected URL outside Sterlites/LocalWhisper Releases.'
    }

    Update-UI 2 0.16 "Found $latestTag — Starting Download…" ("Fetching SHA-256 manifest and LocalWhisper.exe ({0:N1} MB)…" -f ($exeAsset.size / 1MB)) 'sky' "Updating v$CurrentVersion -> $latestTag"
    Write-Log "UPDATE_DOWNLOADING tag=$latestTag size=$($exeAsset.size)"
    Invoke-WebRequest -Uri $shaUrl -OutFile $shaTmp -Headers $headers -UseBasicParsing -TimeoutSec 30
    Download-WithProgress -url $exeUrl -destPath $newPath -tag $latestTag

    Update-UI 3 0.78 'Verifying SHA-256 Integrity…' 'Computing cryptographic SHA-256 digest of downloaded binary…' 'sky'
    $expectedLine = (Get-Content -Path $shaTmp -Raw).Trim()
    $expectedHash = ($expectedLine -split '\s+')[0].Trim().ToUpperInvariant()
    $actualHash   = (Get-FileHash -Path $newPath -Algorithm SHA256).Hash.ToUpperInvariant()

    if ([string]::IsNullOrWhiteSpace($expectedHash) -or $actualHash -ne $expectedHash) {
        Write-Log "UPDATE_SHA256_MISMATCH expected=$expectedHash actual=$actualHash"
        Remove-Item -Force -ErrorAction SilentlyContinue $newPath, $shaTmp
        throw "SHA-256 checksum mismatch! Expected $expectedHash, got $actualHash. Existing EXE untouched."
    }
    Write-Log "UPDATE_VERIFIED_SHA256 tag=$latestTag sha256=$actualHash"
    Update-UI 4 0.86 'SHA-256 Verified · Swapping Binary…' 'Stopping current instance and replacing LocalWhisper.exe safely…' 'sky'

    # Gracefully stop the running LocalWhisper process so the EXE lock is released
    try {
        $proc = Get-Process -Id $CurrentPid -ErrorAction SilentlyContinue
        if ($proc) {
            Stop-Process -Id $CurrentPid -Force -ErrorAction SilentlyContinue
            for ($i = 0; $i -lt 50; $i++) {
                if (-not (Get-Process -Id $CurrentPid -ErrorAction SilentlyContinue)) { break }
                [System.Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 100
            }
        }
    } catch {}

    # Atomic rollback-safe swap
    Remove-Item -Force -ErrorAction SilentlyContinue $bakPath
    Move-Item -Path $ExePath -Destination $bakPath -Force
    try {
        Move-Item -Path $newPath -Destination $ExePath -Force
    } catch {
        Move-Item -Path $bakPath -Destination $ExePath -Force -ErrorAction SilentlyContinue
        throw
    }
    Remove-Item -Force -ErrorAction SilentlyContinue $shaTmp
    Write-Log "UPDATE_SWAPPED tag=$latestTag"

    Update-UI 5 0.94 "Relaunching LocalWhisper $latestTag…" 'Starting updated binary and verifying healthy initialization…' 'sky'
    $started = $null
    try {
        $started = Start-Process -FilePath $ExePath -ArgumentList '--just-updated' -WorkingDirectory (Split-Path -Parent $ExePath) -PassThru
        for ($i = 0; $i -lt 15; $i++) {
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 100
        }
    } catch {
        $started = $null
    }

    if (-not $started -or $started.HasExited) {
        Write-Log "UPDATE_ROLLBACK reason=new_process_failed_to_start"
        Remove-Item -Force -ErrorAction SilentlyContinue $ExePath
        Move-Item -Path $bakPath -Destination $ExePath -Force
        Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path -Parent $ExePath) | Out-Null
        $script:ui.CanClose = $true
        $closeBtn.Visible = $true
        Update-UI 5 1.0 "Rolled Back Safely to v$CurrentVersion" "The new $latestTag binary exited unexpectedly; previous version restored." 'amber'
        while ($form.Visible) {
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 50
        }
        exit 1
    }

    Remove-Item -Force -ErrorAction SilentlyContinue $bakPath
    Write-Log "UPDATE_COMPLETE from=v$CurrentVersion to=$latestTag new_pid=$($started.Id)"
    $script:ui.CanClose = $true
    $closeBtn.Visible = $true
    Update-UI 6 1.0 "Updated to LocalWhisper $latestTag!" "SHA-256 verified and running in your system tray. Closing…" 'emerald' "v$CurrentVersion -> $latestTag · Complete"
    $endAt = (Get-Date).AddSeconds(2.6)
    while ($form.Visible -and (Get-Date) -lt $endAt) {
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 40
    }
    if ($form.Visible) { $form.Close() }
} catch {
    $err = $_.Exception.Message
    Write-Log "UPDATE_ERR $err"
    Remove-Item -Force -ErrorAction SilentlyContinue $newPath, $shaTmp
    $script:ui.CanClose = $true
    $closeBtn.Visible = $true
    Update-UI $script:ui.Step 1.0 'Update Could Not Be Completed' $err 'red'
    while ($form.Visible) {
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 50
    }
} finally {
    try { $form.Dispose() } catch {}
    Remove-Item -Force -ErrorAction SilentlyContinue $PSCommandPath
}
"#;

pub fn trigger_self_update(owner_hwnd: HWND, state: &Arc<Mutex<AppState>>) {
    let prompt = format!(
        "Current version: {}\n\n\
         Check GitHub Releases (Sterlites/LocalWhisper) for a newer LocalWhisper.exe?\n\n\
         • Live glassmorphism progress window for every step\n\
         • Read-only check against GitHub Releases (zero audio or transcripts ever sent)\n\
         • Verifies SHA-256 checksum before replacing the EXE\n\
         • Automatically rolls back if the new binary fails to start",
        embedded::version_build_label()
    );
    let choice = unsafe {
        MessageBoxW(
            owner_hwnd,
            PCWSTR(wide_z(&prompt).as_ptr()),
            PCWSTR(wide_z("LocalWhisper · Check & Update to Latest").as_ptr()),
            MB_YESNO | MB_ICONINFORMATION,
        )
    };
    if choice != IDYES {
        return;
    }

    let Ok(exe_path) = std::env::current_exe() else {
        unsafe {
            let _ = MessageBoxW(
                owner_hwnd,
                PCWSTR(wide_z("Could not locate the running LocalWhisper.exe path.").as_ptr()),
                PCWSTR(wide_z("LocalWhisper Updater").as_ptr()),
                MB_OK | MB_ICONWARNING,
            );
        }
        return;
    };

    let log_path = state
        .lock()
        .ok()
        .map(|st| {
            st.logs.log_daemon("UPDATE_REQUESTED_BY_USER");
            st.data_dir.join("daemon.log")
        })
        .unwrap_or_else(|| exe_path.with_file_name("daemon.log"));

    let pid = std::process::id();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let script_path = std::env::temp_dir().join(format!("localwhisper_updater_{pid}_{nonce}.ps1"));
    if let Err(e) = fs::write(&script_path, format!("\u{FEFF}{UPDATER_PS1}")) {
        let msg = format!("Failed to prepare updater script: {e}");
        unsafe {
            let _ = MessageBoxW(
                owner_hwnd,
                PCWSTR(wide_z(&msg).as_ptr()),
                PCWSTR(wide_z("LocalWhisper Updater").as_ptr()),
                MB_OK | MB_ICONWARNING,
            );
        }
        return;
    }

    let spawn_res = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-STA",
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script_path.to_string_lossy(),
            "-CurrentPid",
            &pid.to_string(),
            "-ExePath",
            &exe_path.to_string_lossy(),
            "-CurrentVersion",
            embedded::APP_VERSION,
            "-CurrentBuild",
            embedded::BUILD_NUMBER,
            "-LogPath",
            &log_path.to_string_lossy(),
        ])
        .spawn();

    if let Err(e) = spawn_res {
        let _ = fs::remove_file(&script_path);
        let msg = format!("Failed to launch Windows PowerShell updater: {e}");
        unsafe {
            let _ = MessageBoxW(
                owner_hwnd,
                PCWSTR(wide_z(&msg).as_ptr()),
                PCWSTR(wide_z("LocalWhisper Updater").as_ptr()),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}
