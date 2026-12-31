# -*- coding: utf-8 -*-
import sys
sys.stdout.reconfigure(encoding='utf-8')
src = open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8').read().splitlines()
for i, line in enumerate(src[820:860], start=821):
    print(i, line)
