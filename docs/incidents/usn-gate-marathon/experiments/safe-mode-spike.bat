@echo off
rem SAFE-MODE SPIKE RUN - run this as admin while in safe mode
setlocal
set "LOG=%~dp0..\core\safe-mode-result.txt"
set "EXE=%~dp0..\core\target\release\spike-usn.exe"

echo ===== SAFE MODE SPIKE ===== > "%LOG%"
echo time: %date% %time% >> "%LOG%"

echo [1] probe --zero (no admin needed normally) >> "%LOG%"
"%EXE%" --zero >> "%LOG%" 2>&1

echo [2] probe --matrix >> "%LOG%"
"%EXE%" --matrix >> "%LOG%" 2>&1

echo [3] FULL BENCH on D: >> "%LOG%"
"%EXE%" D: >> "%LOG%" 2>&1

echo ===== DONE ===== >> "%LOG%"
echo.
echo Result written to: %LOG%
echo Now you can reboot back to normal mode (msconfig - uncheck safe boot).
pause
