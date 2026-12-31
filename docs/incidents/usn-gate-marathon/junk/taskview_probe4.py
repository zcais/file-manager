import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\api.ts', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
i = s.find('interface VolStatus')
print(s[i:s.find('}', i)+1])
