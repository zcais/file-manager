@echo off
REM ==== Disable Xiaomi VirtualFileSystem2 (Dokan FSD) for A/B test ====
REM Run as Administrator. Reboot required to take effect.
REM Restore command (run as admin):
REM   sc config VirtualFileSystem2 start= auto

echo ===== [1] current config =====
sc qc VirtualFileSystem2 | findstr /C:"START_TYPE" /C:"BINARY_PATH"

echo ===== [2] set start= disabled =====
sc config VirtualFileSystem2 start= disabled
if errorlevel 1 (
    echo FAILED: could not set start type. Are you running as Administrator?
    pause
    exit /b 1
)

echo ===== [3] verify =====
sc qc VirtualFileSystem2 | findstr /C:"START_TYPE"

echo.
echo ===== done =====
echo VirtualFileSystem2 is now DISABLED.
echo Please REBOOT to unload it from the filesystem stack.
echo After reboot, tell the assistant to run the probe again.
echo.
echo To restore later, run as Administrator:
echo   sc config VirtualFileSystem2 start= auto
echo.
pause
