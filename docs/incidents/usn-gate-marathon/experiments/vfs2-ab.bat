@echo off
rem Stop VirtualFileSystem2 legacy filter, probe, restart. Admin required.
title VFS2 stop - probe - restart
net session >nul 2>&1
if %ERRORLEVEL% NEQ 0 (
  echo [X] Not running as Administrator. Right-click, "Run as administrator".
  pause
  exit /b 1
)
cd /d "%~dp0..\core"
set L=vfs2-test.log

echo ===== VFS2 state before ===== > "%L%"
sc query VirtualFileSystem2 >> "%L%" 2>&1

echo. >> "%L%"
echo ===== stop VirtualFileSystem2 ===== >> "%L%"
sc stop VirtualFileSystem2 >> "%L%" 2>&1
timeout /t 2 >nul
sc query VirtualFileSystem2 | findstr STATE >> "%L%" 2>&1

echo. >> "%L%"
echo ===== probe matrix with VFS2 stopped ===== >> "%L%"
target\release\spike-usn.exe --matrix >> "%L%" 2>&1

echo. >> "%L%"
echo ===== restart VirtualFileSystem2 ===== >> "%L%"
sc start VirtualFileSystem2 >> "%L%" 2>&1

echo ===== vfs2-test.log =====
type "%L%"
echo.
echo If probe shows QUERY OK while VFS2 stopped = VFS2 was the blocker.
pause
