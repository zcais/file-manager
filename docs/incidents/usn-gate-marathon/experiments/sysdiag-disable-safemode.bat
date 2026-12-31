@echo off
rem ===== RUN IN SAFE MODE, AS ADMIN =====
rem Disables sysdiag autostart so it will NOT load on the NEXT normal boot.
rem Safe mode has no Huorong user-mode guardian, so registry edit is allowed here.
setlocal
set "LOG=%~dp0..\core\sysdiag-safeboot.txt"

echo ===== SYSDIAG SAFE-MODE DISABLE ===== > "%LOG%"
echo time: %date% %time% >> "%LOG%"

echo [1] current driver state >> "%LOG%"
sc query sysdiag >> "%LOG%" 2>&1

echo [2] set Start=4 (disabled) for next normal boot >> "%LOG%"
reg add HKLM\SYSTEM\CurrentControlSet\Services\sysdiag /v Start /t REG_DWORD /d 4 /f >> "%LOG%" 2>&1
reg query HKLM\SYSTEM\CurrentControlSet\Services\sysdiag /v Start >> "%LOG%" 2>&1

echo [3] probe now (sysdiag still loaded in THIS boot; err=1 expected here) >> "%LOG%"
"%~dp0..\core\target\release\spike-usn.exe" --probe >> "%LOG%" 2>&1

echo ===== DONE. Now reboot to NORMAL mode. ===== >> "%LOG%"
type "%LOG%"
echo.
echo Log saved. Reboot to normal mode now.
pause
