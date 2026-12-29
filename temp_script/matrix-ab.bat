@echo off
rem A/B test: FSCTL with Huorong ON vs OFF. No admin needed.
title Matrix Probe - Huorong A/B
cd /d "%~dp0..\core"
set L=matrix-result.log

echo ===== round 1: Huorong ACTIVE ===== > "%L%"
target\release\spike-usn.exe --matrix >> "%L%" 2>&1
echo [1/2] done with Huorong active.
echo.
echo ==========================================================
echo  NOW EXIT Huorong: right-click tray icon - exit
echo  then come back and press any key...
echo ==========================================================
pause >nul

echo. >> "%L%"
echo ===== round 2: Huorong EXITED ===== >> "%L%"
target\release\spike-usn.exe --matrix >> "%L%" 2>&1
echo [2/2] done with Huorong exited.
echo.
echo ===== Results =====
type "%L%"
echo.
echo If round 2 shows QUERY OK, Huorong was the blocker.
echo Add core\target\release\ to Huorong trust zone, then re-enable Huorong.
pause
