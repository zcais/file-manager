import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
i = s.find('fn search_files')
print(s[i:i+700])
print('=== swap site ===')
j = s.find('*state.idx.write()')
if j < 0:
    j = s.find('idx.write()')
print(s[max(0,j-200):j+300])
