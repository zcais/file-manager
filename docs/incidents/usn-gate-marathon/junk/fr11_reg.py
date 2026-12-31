# -*- coding: utf-8 -*-
"""g: 注册 stats 三命令"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')
p = r'D:\文件管理系统\web\src-tauri\src\main.rs'
s = io.open(p, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
n = s.replace('\r\n', '\n')
old = """            pinyin_get,
            pinyin_set,"""
new = """            pinyin_get,
            pinyin_set,
            stats_top_files,
            stats_volumes,
            stats_exts,"""
assert n.count(old) == 1
n = n.replace(old, new, 1)
out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('registered')
