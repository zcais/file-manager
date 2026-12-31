import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
import re
# 所有 MemoryIndex 构造点
for m in re.finditer(r'MemoryIndex::new\(\)', s):
    line = s[:m.start()].count('\n')
    print('MemoryIndex::new() at line ~%d' % line)
    print(s[max(0,m.start()-300):m.end()+150])
    print('---')
