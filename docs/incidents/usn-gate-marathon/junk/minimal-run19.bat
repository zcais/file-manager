@echo off
rem E18: QUERY + ENUM with proper MFT_ENUM_DATA_V0 24B input (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E25 real-monitor-crate %date% %time% >> "%OUT%"
e25-drive.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
