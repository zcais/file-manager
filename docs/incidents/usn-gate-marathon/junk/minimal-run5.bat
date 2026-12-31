@echo off
rem E5: rebuilt draft exe (new hash) (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E5 rebuilt usn_search %date% %time% >> "%OUT%"
usnsearch-rebuilt.exe info D >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
