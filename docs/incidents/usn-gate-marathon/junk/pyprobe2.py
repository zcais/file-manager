import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
i = s.find('fn rename')
out = s[i:i+1600] if i >= 0 else 'NOT FOUND'
sys.stdout.write(out)
