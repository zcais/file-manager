@echo off
rem draft recheck: run draft usn_search against FSCTL 36/44/46 right now (ASCII only)
set DRAFT=C:\Users\10588\.zcode\workspace\draft-2fbe502d-853c-455b-a407-54d36455c8f6
set OUT=%~dp0draft-recheck-result.txt
cd /d "%~dp0"
echo == draft recheck %date% %time% == > "%OUT%"
net session >nul 2>&1 && (echo [elev] net session OK = elevated) >> "%OUT%" 2>&1 || (echo [elev] FAIL = NOT elevated) >> "%OUT%" 2>&1
echo ---- info D ---- >> "%OUT%" 2>&1
"%DRAFT%\target\release\usn_search.exe" info D >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo ---- changes D -n 5 ---- >> "%OUT%" 2>&1
"%DRAFT%\target\release\usn_search.exe" changes D -n 5 >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo ---- search D usn_search_e2e --path -n 3 ---- >> "%OUT%" 2>&1
"%DRAFT%\target\release\usn_search.exe" search D usn_search_e2e --path -n 3 >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"
echo == done == >> "%OUT%"
