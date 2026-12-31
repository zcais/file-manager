import io, sys
sys.stdout.reconfigure(encoding='utf-8')
p = r'D:\文件管理系统\web\src-tauri\src\main.rs'
s = io.open(p, encoding='utf-8', newline='').read()
norm = s.replace('\r\n', '\n')
i = norm.find('struct MemoryIndex')
print('FOUND', i)
print(repr(norm[i:i+300]))
