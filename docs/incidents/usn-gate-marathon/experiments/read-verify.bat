@echo off
REM READ-verify v2: everything logged to file
setlocal
set ROOT=%~dp0..
set EXE=%ROOT%\core\target\release\spike-usn.exe
set LOG=%ROOT%\core\read-verify-result.txt

net session >nul 2>&1
if %errorlevel% neq 0 (
    echo [!] Not elevated. Right-click this .bat and choose Run as administrator.
    pause
    exit /b 1
)

echo == ELEVATION == > "%LOG%"
whoami /groups | findstr /C:"S-1-16-12288" >> "%LOG%" 2>&1
whoami /priv | findstr /C:"ManageVolume" >> "%LOG%" 2>&1
echo. >> "%LOG%"
echo == fsutil queryjournal D: == >> "%LOG%"
fsutil usn queryjournal D: >> "%LOG%" 2>&1
echo. >> "%LOG%"
echo == spike --rdbypass (READ direct) == >> "%LOG%"
"%EXE%" --rdbypass 0x01db99fdeb6cf4c5 >> "%LOG%" 2>&1
echo. >> "%LOG%"
echo == spike --probe == >> "%LOG%"
"%EXE%" --probe >> "%LOG%" 2>&1
echo DONE >> "%LOG%"
echo.
echo ============ RESULT ============
type "%LOG%"
echo.
pause
