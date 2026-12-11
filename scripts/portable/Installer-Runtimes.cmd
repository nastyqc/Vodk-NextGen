@echo off
cd /d "%~dp0"

echo Installing verified upstream runtime components.
echo Review the component licenses before installation.

powershell.exe -NoProfile -File "%~dp0scripts\get-runtimes.ps1" -Destination "%~dp0Engine" -Components D3D12,DLSS,Streamline,FSR,XeSS,SDL3

if errorlevel 1 (
    echo Runtime installation failed.
    pause
    exit /b 1
)

echo Runtime installation completed.
pause
