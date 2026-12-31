@echo off
REM ==== Final A/B: stop Huorong daemon + kernel driver, probe, then restore ====
REM All output goes to console; run as Administrator.
pushd "%~dp0..\core\target\release"

echo ===== [1] services BEFORE =====
sc query HipsDaemon | findstr /C:"STATE"
sc query sysdiag   | findstr /C:"STATE"

echo ===== [2] stop user-mode daemon (HipsDaemon) =====
net stop HipsDaemon

echo ===== [3] stop kernel driver (sysdiag) =====
sc stop sysdiag
set /a i=0
:waitloop
sc query sysdiag | findstr /C:"STOPPED" >nul && goto stopped
timeout /t 1 /nobreak >nul
set /a i+=1
if %i% lss 15 goto waitloop
echo WARN: sysdiag did not reach STOPPED within 15s
:stopped
sc query sysdiag | findstr /C:"STATE"

echo ===== [4] probe with sysdiag truly stopped =====
spike-usn.exe --probe

echo ===== [5] restore: start sysdiag + HipsDaemon =====
sc start sysdiag
net start HipsDaemon

echo ===== [6] services AFTER =====
sc query sysdiag   | findstr /C:"STATE"
sc query HipsDaemon | findstr /C:"STATE"
echo ===== done (window stays open) =====
popd
pause
