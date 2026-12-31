@echo off
rem binary-identity A/B: draft exe vs probe exe, both copied to a plain ASCII dir
set DRAFT=C:\Users\10588\.zcode\workspace\draft-2fbe502d-853c-455b-a407-54d36455c8f6
set AB=C:\ProgramData\usn-ab
set OUT=%~dp0ab-pathhash-result.txt
cd /d C:\
if not exist "%AB%" mkdir "%AB%"
echo == ab binary identity %date% %time% == > "%OUT%"
whoami >> "%OUT%" 2>&1

echo ---- hashes ---- >> "%OUT%" 2>&1
certutil -hashfile "%DRAFT%\target\release\usn_search.exe" SHA256 >> "%OUT%" 2>&1
certutil -hashfile "D:\文件管理系统\core\target\debug\usn-diagnose.exe" SHA256 >> "%OUT%" 2>&1

echo ---- E1: draft exe at new path ---- >> "%OUT%" 2>&1
copy /y "%DRAFT%\target\release\usn_search.exe" "%AB%\usnsearch-copy.exe" >> "%OUT%" 2>&1
"%AB%\usnsearch-copy.exe" info D >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"

echo ---- E2: probe exe at new path ---- >> "%OUT%" 2>&1
copy /y "D:\文件管理系统\core\target\debug\usn-diagnose.exe" "%AB%\usndiag-copy.exe" >> "%OUT%" 2>&1
"%AB%\usndiag-copy.exe" D: >> "%OUT%" 2>&1
echo exit=%errorlevel% >> "%OUT%"

echo == done == >> "%OUT%"
