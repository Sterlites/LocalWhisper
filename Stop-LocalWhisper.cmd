@echo off
setlocal
set "ROOT=%~dp0"
if exist "%ProgramFiles%\PowerShell\7\pwsh.exe" (
    "%ProgramFiles%\PowerShell\7\pwsh.exe" -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\install-and-start.ps1" -Stop
) else (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\install-and-start.ps1" -Stop
)
if errorlevel 1 (
    echo.
    echo Could not stop LocalWhisper. See message above.
    pause
)
