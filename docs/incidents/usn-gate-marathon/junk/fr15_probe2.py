import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
# Hit 结构定义
i = s.find('struct Hit')
print(s[max(0,i-200):i+500])
