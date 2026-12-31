@echo off
rem E9: patched lowercase kernel32.dll import name (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E9 lowercase-import-name %date% %time% >> "%OUT%"
min-lowercase.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
