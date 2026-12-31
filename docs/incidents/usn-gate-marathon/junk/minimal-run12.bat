@echo off
rem E12: raw CreateFileW + windows-crate DeviceIoControl (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E12 raw-create-win-dic %date% %time% >> "%OUT%"
minimal_usn7.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
