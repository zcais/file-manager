import io, sys
sys.stdout.reconfigure(encoding='utf-8')
# 生成管理员提权的关闭+构建+启动一键脚本（bat，ASCII only）
bat = r'''@echo off
chcp 65001 >nul
net session >nul 2>&1
if %errorlevel% neq 0 (
    echo [!] This script requires Administrator. Requesting elevation...
    powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    exit /b
)
echo [1/3] Stopping app-tauri...
taskkill /f /im app-tauri.exe >nul 2>&1
timeout /t 2 /nobreak >nul
echo [2/3] Building release...
cd /d D:\wenjian-manager\web\src-tauri
'''
# 中文路径不能硬编码在 bat 里（GBK/UTF-8 编码坑）——用 %~dp0 相对不可行（bat 在 temp_script）。
# 方案：powershell 一行提权构建（PS1 无 BOM 坑 → 用 -EncodedCommand）
import base64
ps = '''
$ErrorActionPreference = 'Stop'
try {
  Stop-Process -Name app-tauri -Force -ErrorAction Stop
  Start-Sleep -Seconds 2
} catch {}
Write-Host '[1/2] killed'
Set-Location 'D:\\文件管理系统\\web\\src-tauri'
Write-Host '[2/2] building...'
& cargo build --release --features custom-protocol 2>&1 | Select-Object -Last 2
Start-Process -FilePath 'D:\\文件管理系统\\web\\src-tauri\\target\\release\\app-tauri.exe' -WorkingDirectory 'D:\\文件管理系统\\web\\src-tauri\\target\\release'
Write-Host 'launched'
'''
enc = base64.b64encode(ps.encode('utf-16-le')).decode('ascii')
b64 = 'powershell -NoProfile -EncodedCommand ' + enc
sys.stdout.write('Copy this line into an ADMIN terminal:\n\n' + b64 + '\n')
io.open(r'D:\文件管理系统\temp_script\rebuild-elevated.txt', 'w', encoding='utf-8').write(b64)
