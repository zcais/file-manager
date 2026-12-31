@echo off
rem E16: QUERY x2 (fresh handles) then ENUM then READ (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E16 double-query-enum-read %date% %time% >> "%OUT%"
minimal_usn10.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
