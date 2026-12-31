@echo off
rem minimal probe A/B (ASCII only), results to C:\ProgramData\usn-ab\minimal-result.txt
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == minimal no-priv-call %date% %time% == > "%OUT%"
whoami >> "%OUT%" 2>&1

echo ---- A: minimal_usn (no AdjustTokenPrivileges) ---- >> "%OUT%" 2>&1
minimal_usn.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"

echo == done == >> "%OUT%"
