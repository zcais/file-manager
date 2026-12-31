@echo off
rem E17: QUERY then ENUM same handle, then ENUM on reopened handle (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E17 same-handle-enum %date% %time% >> "%OUT%"
minimal_usn11.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
