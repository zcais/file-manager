# -*- coding: utf-8 -*-
import sys
sys.stdout.reconfigure(encoding='utf-8')
src = open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8').read().splitlines()
for i, line in enumerate(src, start=1):
    if 'query_journal(h' in line or 'spawn_monitor(apph' in line or 'load_from_store(&app.state' in line:
        print(i, line.strip())
