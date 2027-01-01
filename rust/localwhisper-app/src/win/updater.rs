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

/// PowerShell out-of-process self-updater script.
/// Keeps LocalWhisper.exe 100% air-gapped (0 networking crates, 0 networking DLL imports,
/// 0 background traffic) while giving users a 1-click SHA-256 verified atomic updater
/// with automatic rollback if the new binary fails to start.
const UPDATER_PS1: &str = r#"param(
    [Parameter(Mandatory=$true)][int]$CurrentPid,
    [Parameter(Mandatory=$true)][string]$ExePath,
    [Parameter(Mandatory=$true)][string]$CurrentVersion,
    [Parameter(Mandatory=$true)][string]$CurrentBuild,
    [Parameter(Mandatory=$true)][string]$LogPath
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms

function Write-Log([string]$msg) {
    try {
        $ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
        Add-Content -Path $LogPath -Value "$ts | $msg" -Encoding UTF8
    } catch {}
}

function Show-Box([string]$title, [string]$body, [string]$icon = 'Information') {
    $ic = [System.Windows.Forms.MessageBoxIcon]::$icon
    [void][System.Windows.Forms.MessageBox]::Show($body, $title, [System.Windows.Forms.MessageBoxButtons]::OK, $ic)
}

function Parse-SemVer([string]$v) {
    $clean = ($v -replace '^[vV]', '').Split('-')[0].Split('+')[0]
    try { return [version]$clean } catch { return [version]'0.0.0' }
}

$newPath = "$ExePath.new"
$bakPath = "$ExePath.bak"
$shaTmp  = "$ExePath.sha256.tmp"

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Write-Log "UPDATE_CHECK current=v$CurrentVersion build=$CurrentBuild"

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
        Show-Box 'LocalWhisper Updater' "You are already running the latest release ($latestTag, Build #$CurrentBuild)." 'Information'
        exit 0
    }

    $exeAsset = $rel.assets | Where-Object { $_.name -eq 'LocalWhisper.exe' } | Select-Object -First 1
    $shaAsset = $rel.assets | Where-Object { $_.name -eq 'LocalWhisper.exe.sha256' } | Select-Object -First 1
    if (-not $exeAsset -or -not $shaAsset) {
        Write-Log "UPDATE_ERR missing_assets tag=$latestTag"
        Show-Box 'LocalWhisper Updater' "Release $latestTag is missing LocalWhisper.exe or its SHA-256 checksum asset. Aborting safely." 'Warning'
        exit 1
    }

    $allowedPrefix = 'https://github.com/Sterlites/LocalWhisper/releases/download/'
    $exeUrl = [string]$exeAsset.browser_download_url
    $shaUrl = [string]$shaAsset.browser_download_url
    if (-not $exeUrl.StartsWith($allowedPrefix) -or -not $shaUrl.StartsWith($allowedPrefix)) {
        Write-Log "UPDATE_ERR untrusted_download_url tag=$latestTag"
        Show-Box 'LocalWhisper Updater — Blocked' "Refused to download from an unexpected URL outside Sterlites/LocalWhisper Releases." 'Error'
        exit 1
    }

    Write-Log "UPDATE_DOWNLOADING tag=$latestTag size=$($exeAsset.size)"
    Invoke-WebRequest -Uri $shaUrl -OutFile $shaTmp -Headers $headers -UseBasicParsing -TimeoutSec 30
    Invoke-WebRequest -Uri $exeUrl -OutFile $newPath -Headers $headers -UseBasicParsing -TimeoutSec 300

    $expectedLine = (Get-Content -Path $shaTmp -Raw).Trim()
    $expectedHash = ($expectedLine -split '\s+')[0].Trim().ToUpperInvariant()
    $actualHash   = (Get-FileHash -Path $newPath -Algorithm SHA256).Hash.ToUpperInvariant()

    if ([string]::IsNullOrWhiteSpace($expectedHash) -or $actualHash -ne $expectedHash) {
        Write-Log "UPDATE_SHA256_MISMATCH expected=$expectedHash actual=$actualHash"
        Remove-Item -Force -ErrorAction SilentlyContinue $newPath, $shaTmp
        Show-Box 'LocalWhisper Updater — Verification Failed' "SHA-256 checksum mismatch for $latestTag!`n`nExpected: $expectedHash`nActual:   $actualHash`n`nUpdate aborted; your existing LocalWhisper.exe was not modified." 'Error'
        exit 1
    }
    Write-Log "UPDATE_VERIFIED_SHA256 tag=$latestTag sha256=$actualHash"

    # Gracefully stop the running LocalWhisper process so the EXE lock is released
    try {
        $proc = Get-Process -Id $CurrentPid -ErrorAction SilentlyContinue
        if ($proc) {
            Stop-Process -Id $CurrentPid -Force -ErrorAction SilentlyContinue
            for ($i = 0; $i -lt 50; $i++) {
                if (-not (Get-Process -Id $CurrentPid -ErrorAction SilentlyContinue)) { break }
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

    # Launch updated EXE and verify it stays alive; rollback automatically if it fails to start
    $started = $null
    try {
        $started = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path -Parent $ExePath) -PassThru
        Start-Sleep -Milliseconds 1500
    } catch {
        $started = $null
    }

    if (-not $started -or $started.HasExited) {
        Write-Log "UPDATE_ROLLBACK reason=new_process_failed_to_start"
        Remove-Item -Force -ErrorAction SilentlyContinue $ExePath
        Move-Item -Path $bakPath -Destination $ExePath -Force
        Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path -Parent $ExePath) | Out-Null
        Show-Box 'LocalWhisper Updater — Rolled Back' "The new $latestTag binary failed to start cleanly, so LocalWhisper automatically restored v$CurrentVersion." 'Warning'
        exit 1
    }

    Remove-Item -Force -ErrorAction SilentlyContinue $bakPath
    Write-Log "UPDATE_COMPLETE from=v$CurrentVersion to=$latestTag new_pid=$($started.Id)"
    Show-Box 'LocalWhisper Updated' "LocalWhisper was verified (SHA-256) and updated from v$CurrentVersion to $latestTag!`n`nThe new version is now running in your system tray." 'Information'
} catch {
    $err = $_.Exception.Message
    Write-Log "UPDATE_ERR $err"
    Remove-Item -Force -ErrorAction SilentlyContinue $newPath, $shaTmp
    Show-Box 'LocalWhisper Updater' "Update could not be completed:`n$err`n`nYour existing LocalWhisper.exe was left intact." 'Warning'
} finally {
    Remove-Item -Force -ErrorAction SilentlyContinue $PSCommandPath
}
"#;

pub fn trigger_self_update(owner_hwnd: HWND, state: &Arc<Mutex<AppState>>) {
    let prompt = format!(
        "Current version: {}\n\n\
         Check GitHub Releases (Sterlites/LocalWhisper) for a newer LocalWhisper.exe?\n\n\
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
    if let Err(e) = fs::write(&script_path, UPDATER_PS1) {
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
