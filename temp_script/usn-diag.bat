@echo off
rem ASCII-only diagnostic + repair + benchmark, one admin run.
title USN Diag + Repair + Spike Benchmark

net session >nul 2>&1
if %ERRORLEVEL% NEQ 0 (
  echo [X] Not running as Administrator. Right-click this bat, "Run as administrator".
  pause
  exit /b 1
)

cd /d "%~dp0..\core"
set L=fsutil-diag.log
echo ===== fsutil arbitration ===== > "%L%"

echo [1] ntfsinfo D: ^(is it really NTFS?^) >> "%L%"
fsutil fsinfo ntfsinfo D: >> "%L%" 2>&1

echo. >> "%L%"
echo [2] queryjournal C: >> "%L%"
fsutil usn queryjournal C: >> "%L%" 2>&1

echo. >> "%L%"
echo [3] queryjournal D: >> "%L%"
fsutil usn queryjournal D: >> "%L%" 2>&1

echo. >> "%L%"
echo [4] createjournal D: ^(system tool creates^) >> "%L%"
fsutil usn createjournal m=134217728 a=16777216 D:\ >> "%L%" 2>&1

echo. >> "%L%"
echo [5] queryjournal D: after create >> "%L%"
fsutil usn queryjournal D: >> "%L%" 2>&1

echo. >> "%L%"
echo [6] fltmc filters ^(minifilter drivers^) >> "%L%"
fltmc filters >> "%L%" 2>&1

echo. >> "%L%"
echo [7] spike benchmark with journal ensured >> "%L%"
target\release\spike-usn.exe D:\ >> "%L%" 2>&1
echo EXITCODE=%ERRORLEVEL% >> "%L%"

echo ===== Results =====
type "%L%"
echo.
echo ===== Done. Window can be closed. =====
pause
