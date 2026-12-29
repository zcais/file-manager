@echo off
rem Driver-level A/B: stop sysdiag kernel driver, probe, restart. Admin required.
title sysdiag stop - probe - restart
net session >nul 2>&1
if %ERRORLEVEL% NEQ 0 (
  echo [X] Not running as Administrator. Right-click, "Run as administrator".
  pause
  exit /b 1
)
cd /d "%~dp0..\core"
set L=sysdiag-test.log

echo ===== filter instances on volumes ===== > "%L%"
fltmc instances >> "%L%" 2>&1

echo. >> "%L%"
echo ===== stop sysdiag ===== >> "%L%"
sc stop sysdiag >> "%L%" 2>&1
timeout /t 2 >nul
sc query sysdiag | findstr STATE >> "%L%" 2>&1

echo. >> "%L%"
echo ===== probe matrix while sysdiag stopped ===== >> "%L%"
target\release\spike-usn.exe --matrix >> "%L%" 2>&1

echo. >> "%L%"
echo ===== restart sysdiag ===== >> "%L%"
sc start sysdiag >> "%L%" 2>&1

echo ===== sysdiag-test.log =====
type "%L%"
echo.
echo If probe shows QUERY OK while stopped = driver was the blocker.
pause
