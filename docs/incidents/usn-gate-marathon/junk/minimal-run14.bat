@echo off
rem E14: E6 probe + AdjustTokenPrivileges before FSCTL (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E14 win-crate-plus-privadjust %date% %time% >> "%OUT%"
minimal_usn8.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
