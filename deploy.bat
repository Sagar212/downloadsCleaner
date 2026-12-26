@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0deploy.ps1" -Launch %*
if errorlevel 1 (
    echo.
    echo Build/Deploy failed.
    pause
    exit /b 1
)
pause
