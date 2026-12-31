# -*- coding: utf-8 -*-
"""FR-15 过滤落地：在 size/mtime 补齐之后（path_of 循环后）应用过滤器"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
# 找 path_of 补齐循环的结尾（for h in hits.iter_mut() 的闭合之后）
i = s.find('for h in hits.iter_mut()')
j = s.find('    hits', i)
if j < 0:
    j = s.find('    (mut hits', i)
k = s.find('\n    }\n', i)
print('--- after loop ---')
print(s[k:k+700])
