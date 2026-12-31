@echo off
rem E7: raw FFI + oleaut32 import (ASCII only)
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E7 raw-ffi-plus-oleaut32 %date% %time% >> "%OUT%"
minimal_usn3.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
