import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\components\FilePreview.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
print(s[3500:5600])
