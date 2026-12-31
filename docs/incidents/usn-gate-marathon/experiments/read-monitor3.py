# -*- coding: utf-8 -*-
import sys
sys.stdout.reconfigure(encoding='utf-8')
src = open(r'D:\文件管理系统\core\crates\monitor\src\lib.rs', encoding='utf-8').read().splitlines()
for i, line in enumerate(src[486:545], start=487):
    print(i, line)
