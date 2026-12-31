@echo off
rem binary-identity A/B (ASCII only), results to C:\ProgramData\usn-ab\result.txt
cd /d C:\ProgramData\usn-ab
set OUT=C:\ProgramData\usn-ab\result.txt
echo == ab binary identity %date% %time% == > "%OUT%"
whoami >> "%OUT%" 2>&1

echo ---- E1: draft exe copied to plain ASCII dir ---- >> "%OUT%" 2>&1
usnsearch-copy.exe info D >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"

echo ---- E2: probe exe copied to plain ASCII dir ---- >> "%OUT%" 2>&1
usndiag-copy.exe D: >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"

echo ---- E3: draft exe run from original deep path ---- >> "%OUT%" 2>&1
C:\Users\10588\.zcode\workspace\draft-2fbe502d-853c-455b-a407-54d36455c8f6\target\release\usn_search.exe info D >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"

echo == done == >> "%OUT%"
