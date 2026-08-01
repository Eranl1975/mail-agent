@echo off
REM Mail Agent — Windows Setup (CMD wrapper)
REM
REM This simply launches the PowerShell setup script.
REM Right-click this file and choose "Run as administrator" for best results.

echo.
echo  Mail Agent Setup
echo  ================
echo  Launching PowerShell installer...
echo.

powershell -ExecutionPolicy Bypass -File "%~dp0setup.ps1"

if errorlevel 1 (
    echo.
    echo  Setup encountered errors. See messages above.
    pause
) else (
    echo.
    echo  Press any key to close...
    pause >nul
)
