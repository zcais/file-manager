@echo off
rem E13: migrated usn-diagnose at C:\ProgramData\usn-ab + rerun E6 probe (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E13 migrated-diagnose-at-ab-dir %date% %time% >> "%OUT%"
migrated-diagnose.exe D: >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo ---- E6 rerun ---- >> "%OUT%" 2>&1
minimal_usn2.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
