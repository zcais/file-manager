@echo off
rem E15: E6 probe + benign probes 10/25 before QUERY (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E15 benign-probes-first %date% %time% >> "%OUT%"
minimal_usn9.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
