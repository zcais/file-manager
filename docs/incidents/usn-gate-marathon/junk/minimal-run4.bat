@echo off
rem E4: minimal probe running from inside the draft workspace (ASCII path)
set OUT=C:\ProgramData\usn-ab\minimal-result.txt
echo == E4 run-from-draft-dir %date% %time% >> "%OUT%"
C:\Users\10588\.zcode\workspace\draft-2fbe502d-853c-455b-a407-54d36455c8f6\minimal_usn.exe >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
