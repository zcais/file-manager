import io, sys
sys.stdout.reconfigure(encoding='utf-8')
try:
    s = io.open(r'D:\文件管理系统\web\src\components\FilePreview.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
    print('=== FilePreview (%d chars) ===' % len(s))
    print(s[:2600])
except OSError as e:
    print('FilePreview.vue missing:', e)
