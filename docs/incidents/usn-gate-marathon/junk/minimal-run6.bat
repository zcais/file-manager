@echo off
rem E6: minimal probe via windows crate (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E6 windows-crate probe %date% %time% >> "%OUT%"
minimal_usn2.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
