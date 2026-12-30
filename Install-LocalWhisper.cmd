@echo off
setlocal
set "ROOT=%~dp0"
if exist "%ProgramFiles%\PowerShell\7\pwsh.exe" (
    "%ProgramFiles%\PowerShell\7\pwsh.exe" -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\install-and-start.ps1" -Install
) else (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\install-and-start.ps1" -Install
)
if errorlevel 1 (
    echo.
    echo LocalWhisper setup encountered an error. See message above.
    pause
)
