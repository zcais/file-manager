@echo off
rem 提权启动 app-tauri 并注入自动快照受管目录（UAC 由启动方触发）
set FM_VOLUME=D:
set FM_MANAGED_DIRS=D:\文件管理系统\temp_files
set FM_VERSIONS_DIR=%LOCALAPPDATA%\filemanager\versions
start "" "D:\文件管理系统\web\src-tauri\target\debug\app-tauri.exe"
