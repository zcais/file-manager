@echo off
rem Detach UCPD minifilter from volumes, probe, re-attach. Admin required.
title UCPD detach - probe - reattach
net session >nul 2>&1
if %ERRORLEVEL% NEQ 0 (
  echo [X] Not running as Administrator. Right-click, "Run as administrator".
  pause
  exit /b 1
)
cd /d "%~dp0..\core"
set L=ucpd-test.log

echo ===== try detach sysdiag (expect denial, sanity check) ===== > "%L%"
fltmc detach sysdiag D: >> "%L%" 2>&1

echo. >> "%L%"
echo ===== detach UCPD from C: and D: ===== >> "%L%"
fltmc detach UCPD C: >> "%L%" 2>&1
fltmc detach UCPD D: >> "%L%" 2>&1

echo. >> "%L%"
echo ===== probe matrix with UCPD detached ===== >> "%L%"
target\release\spike-usn.exe --matrix >> "%L%" 2>&1

echo. >> "%L%"
echo ===== re-attach UCPD ===== >> "%L%"
fltmc attach UCPD C: >> "%L%" 2>&1
fltmc attach UCPD D: >> "%L%" 2>&1
fltmc instances | findstr /i "ucpd sysdiag" >> "%L%" 2>&1

echo ===== ucpd-test.log =====
type "%L%"
echo.
echo If probe shows QUERY OK while UCPD detached = UCPD was the blocker.
pause
