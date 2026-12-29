@echo off
rem ASCII-only batch (encoding-proof). Run as Administrator.
title T2 Spike - MFT Enum Benchmark

net session >nul 2>&1
if %ERRORLEVEL% NEQ 0 (
  echo [X] Not running as Administrator.
  echo     Close this window, right-click this bat, choose "Run as administrator".
  echo.
  pause
  exit /b 1
)

cd /d "%~dp0..\core"
if not exist "target\release\spike-usn.exe" (
  echo [X] target\release\spike-usn.exe not found. Build first.
  pause
  exit /b 1
)

rem UTF-8 console so the exe's Chinese output displays correctly
chcp 65001 >nul

echo == Running spike as admin (enumerate MFT of drive D:) ==
echo    Output goes to spike-run.log. This takes 1-2 minutes...
echo.
target\release\spike-usn.exe D:\ >spike-run.log 2>&1
set RC=%ERRORLEVEL%
echo EXITCODE=%RC%>>spike-run.log

echo ===== spike-run.log =====
type spike-run.log
echo.
echo ===== Done. Exit code %RC%. You can close this window. =====
pause
