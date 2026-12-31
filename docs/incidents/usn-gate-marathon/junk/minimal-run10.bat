@echo off
rem E10: windows-crate CreateFileW + raw FFI DeviceIoControl (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E10 split-call-face %date% %time% >> "%OUT%"
minimal_usn6.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
