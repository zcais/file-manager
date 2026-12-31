import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\components\FilePreview.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
# load() 的后半 + 挂载逻辑
i = s.find('hasNullByte')
print(s[i:i+1800])
