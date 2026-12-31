@echo off
rem E8: all raw-dylib probe (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E8 all-raw-dylib %date% %time% >> "%OUT%"
minimal_usn5.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
