@echo off
setlocal EnableExtensions
title USN Interceptor Final Test - stop all 3rd-party drivers
cd /d "%~dp0..\core"
set LOG=mi-test.log

net session >nul 2>&1
if errorlevel 1 (
  echo [!] Please run as Administrator.
  pause
  exit /b 1
)

echo === USN interceptor final test: stop all 3rd-party drivers === > "%LOG%"
echo time: %date% %time% >> "%LOG%"

echo --- [0] sysdiag should be GONE after uninstall --- >> "%LOG%"
sc query sysdiag 2>&1 | find "STATE" >> "%LOG%"

echo --- [1] stop Xiaomi user services --- >> "%LOG%"
for %%S in (MiService MiDeviceService MiPlayCastService micont_service) do sc stop %%S >> "%LOG%" 2>&1

echo --- [2] stop 3rd-party kernel drivers --- >> "%LOG%"
for %%D in (MiServiceDaemon XiaomiBusEnumerator netfilter2 XLWFP) do sc stop %%D >> "%LOG%" 2>&1

timeout /t 3 /nobreak >nul

echo --- [3] driver states after stop --- >> "%LOG%"
for %%D in (MiServiceDaemon XiaomiBusEnumerator netfilter2 XLWFP) do (
  echo [%%D] >> "%LOG%"
  sc query %%D 2>&1 | find "STATE" >> "%LOG%"
)

echo --- [4] probe after stop --- >> "%LOG%"
target\release\spike-usn.exe --zero >> "%LOG%" 2>&1

echo --- [5] FULL BENCH on D: volume --- >> "%LOG%"
target\release\spike-usn.exe D: > spike-result.txt 2>&1
type spike-result.txt >> "%LOG%"

echo --- [6] restore drivers and services --- >> "%LOG%"
for %%D in (MiServiceDaemon XiaomiBusEnumerator netfilter2 XLWFP) do sc start %%D >> "%LOG%" 2>&1
for %%S in (MiService MiDeviceService MiPlayCastService micont_service) do sc start %%S >> "%LOG%" 2>&1

echo === DONE. full log saved to core\mi-test.log ===
type "%LOG%"
echo.
echo (If some drivers failed to re-start, a reboot restores everything.)
pause
