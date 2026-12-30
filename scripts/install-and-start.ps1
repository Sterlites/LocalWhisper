param(
    [switch]$Install,
    [switch]$StartOnly,
    [switch]$Stop,
    [switch]$Restart,
    [switch]$Status,
    [switch]$Uninstall,
    [switch]$Silent,
    [switch]$NoLaunch,
    [switch]$EnableAutoStart,
    [switch]$PreferExe,
    [switch]$SkipVerify
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$AppProj = Join-Path $RepoRoot "src\LocalWhisper.App\LocalWhisper.App.csproj"
$OutDir = Join-Path $RepoRoot "src\LocalWhisper.App\bin\Release\net8.0-windows\win-x64"
$AppDll = Join-Path $OutDir "LocalWhisper.dll"
$AppExe = Join-Path $OutDir "LocalWhisper.exe"
$VerifyScript = Join-Path $PSScriptRoot "verify-bundle.ps1"
$StartCmd = Join-Path $RepoRoot "Start-LocalWhisper.cmd"

$DesktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "LocalWhisper.lnk"
$StartMenuLnk = Join-Path ([Environment]::GetFolderPath("Programs")) "LocalWhisper.lnk"
$StartupLnk = Join-Path ([Environment]::GetFolderPath("Startup")) "LocalWhisper.lnk"

function Show-Alert([string]$Message, [string]$Title = "LocalWhisper", [string]$Icon = "Error") {
    Write-Host $Message -ForegroundColor $(if ($Icon -eq "Error") { "Red" } else { "Cyan" })
    if ($Silent) {
        try {
            Add-Type -AssemblyName System.Windows.Forms
            $btn = [System.Windows.Forms.MessageBoxButtons]::OK
            $ico = if ($Icon -eq "Error") { [System.Windows.Forms.MessageBoxIcon]::Error } else { [System.Windows.Forms.MessageBoxIcon]::Information }
            [void][System.Windows.Forms.MessageBox]::Show($Message, $Title, $btn, $ico)
        } catch { }
    }
}

function Remove-Shortcut([string]$Path) {
    if (Test-Path -LiteralPath $Path) {
        Remove-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
        Write-Host "[REMOVED] $Path" -ForegroundColor DarkGray
    }
}

function New-Shortcut([string]$LinkPath, [string]$TargetPath, [string]$WorkingDir, [string]$Description) {
    $shell = New-Object -ComObject WScript.Shell
    $lnk = $shell.CreateShortcut($LinkPath)
    $lnk.TargetPath = $TargetPath
    $lnk.WorkingDirectory = $WorkingDir
    $lnk.WindowStyle = 7
    $lnk.Description = $Description
    $lnk.Save()
    Write-Host "[SHORTCUT] $LinkPath" -ForegroundColor Green
}

function Get-RunningLocalWhisperProcesses {
    try {
        return @(Get-CimInstance Win32_Process -Filter "Name='dotnet.exe' OR Name='LocalWhisper.exe'" -ErrorAction SilentlyContinue |
            Where-Object {
                ($_.ProcessId -ne $PID) -and (
                    ($_.Name -eq 'LocalWhisper.exe') -or
                    ($_.CommandLine -like '*LocalWhisper.dll*')
                )
            })
    } catch {
        return @()
    }
}

function Test-LocalWhisperMutex {
    try {
        $existing = $null
        if ([System.Threading.Mutex]::TryOpenExisting("Local\LocalWhisperWinD_SingleInstance", [ref]$existing)) {
            $existing.Dispose()
            return $true
        }
    } catch { }
    return $false
}

function Stop-RunningLocalWhisper([switch]$Quiet) {
    $procs = Get-RunningLocalWhisperProcesses
    $stoppedAny = $false

    foreach ($proc in $procs) {
        if (-not $Quiet) {
            Write-Host "[STOP] Stopping LocalWhisper (PID $($proc.ProcessId))..." -ForegroundColor Yellow
        }
        try {
            $p = Get-Process -Id $proc.ProcessId -ErrorAction Stop
            [void]$p.CloseMainWindow()
            if (-not $p.WaitForExit(1500)) {
                Stop-Process -Id $proc.ProcessId -Force -ErrorAction SilentlyContinue
            }
            $stoppedAny = $true
        } catch { }
    }

    if ($stoppedAny) {
        $deadline = (Get-Date).AddSeconds(5)
        while ((Get-Date) -lt $deadline) {
            if (-not (Test-LocalWhisperMutex)) { break }
            Start-Sleep -Milliseconds 150
        }
        Start-Sleep -Milliseconds 250
        if (-not $Quiet) { Write-Host "[STOPPED] LocalWhisper is stopped." -ForegroundColor Green }
    } elseif (-not $Quiet) {
        if (Test-LocalWhisperMutex) {
            Write-Host "[WARN] Mutex is still active, but no matching LocalWhisper process was found. Exit it from the system tray icon." -ForegroundColor Yellow
        } else {
            Write-Host "[INFO] LocalWhisper is not currently running." -ForegroundColor DarkGray
        }
    }
    return $stoppedAny
}

function Test-DotnetReady {
    $dotnet = Get-Command dotnet -ErrorAction SilentlyContinue
    if (-not $dotnet) { return @{ HasExe = $false; HasSdk8 = $false; HasWinDesktop8 = $false; ExePath = "" } }
    $sdks = (& dotnet --list-sdks 2>$null) -join "`n"
    $runtimes = (& dotnet --list-runtimes 2>$null) -join "`n"
    return @{
        HasExe = $true
        ExePath = $dotnet.Source
        HasSdk8 = ($sdks -match '(?m)^8\.')
        HasWinDesktop8 = ($runtimes -match '(?m)^Microsoft\.WindowsDesktop\.App\s+8\.')
    }
}

function Needs-Build {
    if (-not (Test-Path -LiteralPath $AppDll)) { return $true }
    $dllTime = (Get-Item -LiteralPath $AppDll).LastWriteTimeUtc
    $sources = Get-ChildItem -LiteralPath (Join-Path $RepoRoot "src") -Recurse -File -Include *.cs, *.csproj |
        Where-Object { $_.FullName -notmatch '\\(bin|obj)\\' }
    foreach ($f in $sources) {
        if ($f.LastWriteTimeUtc -gt $dllTime) { return $true }
    }
    return $false
}

function Start-ViaDotnetHost([string]$DotnetExe) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $DotnetExe
    $psi.Arguments = "`"$AppDll`""
    $psi.WorkingDirectory = $RepoRoot
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    if (-not $p) { throw "Failed to start dotnet host for LocalWhisper.dll" }
    Start-Sleep -Milliseconds 350
    if ($p.HasExited -and $p.ExitCode -ne 0) {
        throw "LocalWhisper exited immediately with code $($p.ExitCode)."
    }
    Write-Host "[STARTED] LocalWhisper is running in your system tray (PID $($p.Id))." -ForegroundColor Green
}

function Start-LocalWhisperApp([string]$DotnetExe) {
    if (Test-LocalWhisperMutex) {
        Write-Host "[INFO] LocalWhisper is already running in your system tray." -ForegroundColor Yellow
        return
    }

    if ($PreferExe -and (Test-Path -LiteralPath $AppExe)) {
        try {
            $p = Start-Process -FilePath $AppExe -WorkingDirectory $RepoRoot -PassThru -ErrorAction Stop
            Start-Sleep -Milliseconds 350
            if (-not $p.HasExited) {
                Write-Host "[STARTED] LocalWhisper.exe (PID $($p.Id))." -ForegroundColor Green
                return
            }
        } catch {
            Write-Host "[WARN] LocalWhisper.exe was blocked ($($_.Exception.Message)); falling back to signed dotnet host..." -ForegroundColor Yellow
        }
    }

    # Default on Windows: launch LocalWhisper.dll via Microsoft-signed dotnet.exe (CreateNoWindow).
    # Avoids Win32Exception (5) "Access is denied" when Smart App Control / AppLocker / AV blocks unsigned apphost .exe files.
    Start-ViaDotnetHost -DotnetExe $DotnetExe
}

try {
    if ($Status) {
        $running = Test-LocalWhisperMutex
        $procs = Get-RunningLocalWhisperProcesses
        if ($running -or $procs.Count -gt 0) {
            $ids = ($procs | ForEach-Object { $_.ProcessId }) -join ", "
            $pidSuffix = if ($ids) { " (PID: $ids)" } else { "" }
            Write-Host "[RUNNING] LocalWhisper is active$pidSuffix." -ForegroundColor Green
            exit 0
        } else {
            Write-Host "[STOPPED] LocalWhisper is not running." -ForegroundColor DarkGray
            exit 1
        }
    }

    if ($Stop) {
        [void](Stop-RunningLocalWhisper)
        exit 0
    }

    if ($Uninstall) {
        Write-Host "Stopping LocalWhisper (if running)..." -ForegroundColor Cyan
        [void](Stop-RunningLocalWhisper -Quiet)
        Write-Host "Removing LocalWhisper shortcuts..." -ForegroundColor Cyan
        Remove-Shortcut $DesktopLnk
        Remove-Shortcut $StartMenuLnk
        Remove-Shortcut $StartupLnk
        Write-Host "Done. Your repository, models, and config.local.json were left intact." -ForegroundColor Green
        exit 0
    }

    # Unblock Mark-of-the-Web on downloaded ZIPs so Windows doesn't block scripts or tinyasr.dll.
    foreach ($rel in @("native\win-x64\tinyasr.dll", "Install-LocalWhisper.cmd", "Start-LocalWhisper.cmd", "Stop-LocalWhisper.cmd", "Uninstall-LocalWhisper.cmd", "scripts\*.ps1")) {
        Get-Item -Path (Join-Path $RepoRoot $rel) -ErrorAction SilentlyContinue | Unblock-File -ErrorAction SilentlyContinue
    }

    $dn = Test-DotnetReady
    $needBuild = Needs-Build

    if (-not $dn.HasExe -or ($needBuild -and -not $dn.HasSdk8) -or (-not $needBuild -and -not $dn.HasWinDesktop8)) {
        if ($Silent) {
            Show-Alert "Missing .NET 8 Desktop Runtime / SDK.`nPlease run Install-LocalWhisper.cmd once to finish setup."
            exit 1
        }
        Write-Host "[SETUP] .NET 8 SDK is required to build/run LocalWhisper." -ForegroundColor Yellow
        if (Get-Command winget -ErrorAction SilentlyContinue) {
            Write-Host "Installing Microsoft.DotNet.SDK.8 via winget..." -ForegroundColor Cyan
            winget install --id Microsoft.DotNet.SDK.8 -e --accept-source-agreements --accept-package-agreements
            $env:Path = [System.Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path", "User")
            $dn = Test-DotnetReady
        }
        if (-not $dn.HasExe -or ($needBuild -and -not $dn.HasSdk8)) {
            throw ".NET 8 SDK not found. Install from https://dotnet.microsoft.com/download/dotnet/8.0 and re-run Install-LocalWhisper.cmd."
        }
    }

    if (($Install -or (-not $StartOnly -and -not $Restart)) -and -not $SkipVerify -and (Test-Path -LiteralPath $VerifyScript)) {
        Write-Host "[1/3] Verifying offline bundle SHA-256 checksums..." -ForegroundColor Cyan
        & $VerifyScript
        if ($LASTEXITCODE -ne 0) { throw "Bundle verification failed. Re-sync the repository and retry." }
    }

    if ($Restart -or $needBuild) {
        [void](Stop-RunningLocalWhisper -Quiet:$Silent)
    }

    if ($needBuild) {
        Write-Host "[2/3] Building LocalWhisper.App (Release, win-x64)..." -ForegroundColor Cyan
        & $dn.ExePath build $AppProj -c Release -r win-x64 --no-self-contained -nologo
        if ($LASTEXITCODE -ne 0) { throw "dotnet build failed with exit code $LASTEXITCODE." }
        if (Test-Path -LiteralPath $AppDll) { Unblock-File -LiteralPath $AppDll -ErrorAction SilentlyContinue }
    } elseif ($Install) {
        Write-Host "[2/3] Build already up to date (skipping rebuild)." -ForegroundColor Green
    }

    if ($Install) {
        Write-Host "[3/3] Creating Desktop & Start Menu shortcuts..." -ForegroundColor Cyan
        New-Shortcut -LinkPath $DesktopLnk -TargetPath $StartCmd -WorkingDirectory $RepoRoot -Description "LocalWhisper — 100% offline voice dictation"
        New-Shortcut -LinkPath $StartMenuLnk -TargetPath $StartCmd -WorkingDirectory $RepoRoot -Description "LocalWhisper — 100% offline voice dictation"

        if ($EnableAutoStart) {
            New-Shortcut -LinkPath $StartupLnk -TargetPath $StartCmd -WorkingDirectory $RepoRoot -Description "LocalWhisper — Start with Windows"
        } elseif (-not $Silent) {
            $ans = Read-Host "Start LocalWhisper automatically when Windows signs in? [y/N]"
            if ($ans -match '^(y|yes)$') {
                New-Shortcut -LinkPath $StartupLnk -TargetPath $StartCmd -WorkingDirectory $RepoRoot -Description "LocalWhisper — Start with Windows"
            }
        }
    }

    if (-not $NoLaunch) {
        Start-LocalWhisperApp -DotnetExe $dn.ExePath
    }

    if ($Install -and -not $Silent) {
        Write-Host ""
        Write-Host "LocalWhisper is installed and ready (100% offline)." -ForegroundColor Green
        Write-Host "  Hotkeys   : Win+D (dictate)  |  Win+Shift+D (template prompt)  |  Esc (cancel)"
        Write-Host "  Start     : Start-LocalWhisper.cmd  (or Desktop shortcut)"
        Write-Host "  Stop      : Stop-LocalWhisper.cmd   (or Tray -> Exit)"
        Write-Host "  Uninstall : Uninstall-LocalWhisper.cmd"
        Write-Host ""
    }
    exit 0
} catch {
    Show-Alert ("LocalWhisper failed:`n`n" + $_.Exception.Message)
    exit 1
}
