import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\components\DetailPanel.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
print(s[1500:4308])
