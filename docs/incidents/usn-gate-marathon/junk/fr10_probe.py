import io, sys
sys.stdout.reconfigure(encoding='utf-8')
# DetailPanel 结构
s = io.open(r'D:\文件管理系统\web\src\components\DetailPanel.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
print('=== DetailPanel (%d chars) ===' % len(s))
print(s[:1500])
# capabilities
try:
    c = io.open(r'D:\文件管理系统\web\src-tauri\capabilities\default.json', encoding='utf-8', errors='replace').read()
    print('\n=== capabilities ===')
    print(c[:600])
except OSError as e:
    print('capabilities missing:', e)
