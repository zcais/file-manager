# -*- coding: utf-8 -*-
"""g4: 注册 pinyin_get/pinyin_set 命令"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')

p = r'D:\文件管理系统\web\src-tauri\src\main.rs'
s = io.open(p, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
n = s.replace('\r\n', '\n')

old = """            resolve_path_chain,
            excludes_get,"""
new = """            resolve_path_chain,
            pinyin_get,
            pinyin_set,
            excludes_get,"""
assert n.count(old) == 1, 'g4 anchor=%d' % n.count(old)
n = n.replace(old, new, 1)

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('g4 applied')
