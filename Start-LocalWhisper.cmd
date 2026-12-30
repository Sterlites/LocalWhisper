@echo off
setlocal
set "ROOT=%~dp0"
if exist "%ProgramFiles%\PowerShell\7\pwsh.exe" (
    start "" /B "%ProgramFiles%\PowerShell\7\pwsh.exe" -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%ROOT%scripts\install-and-start.ps1" -StartOnly -Silent
) else (
    start "" /B powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%ROOT%scripts\install-and-start.ps1" -StartOnly -Silent
)
