@echo off
rem USN diagnose elevated probe v2 (ASCII only; %~dp0 avoids non-ASCII path in script)
cd /d "%~dp0..\core"
echo == elevated run v2 %date% %time% == > "%~dp0usn-diagnose-admin-result.txt"
net session >nul 2>&1 && (echo [elev] net session OK = elevated) >> "%~dp0usn-diagnose-admin-result.txt" 2>&1 || (echo [elev] net session FAIL = NOT elevated) >> "%~dp0usn-diagnose-admin-result.txt" 2>&1
whoami /priv 2>&1 | findstr /i "ManageVolume" >> "%~dp0usn-diagnose-admin-result.txt"
call target\release\usn-diagnose.exe D: >> "%~dp0usn-diagnose-admin-result.txt" 2>&1
call target\release\usn-diagnose.exe C: >> "%~dp0usn-diagnose-admin-result.txt" 2>&1
echo == done == >> "%~dp0usn-diagnose-admin-result.txt"
