import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\App.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
# 导航项与视图注册
for k in ['navItems', 'activeTab', 'switchTab', 'component :is', 'TaskView']:
    i = s.find(k)
    if i >= 0:
        print('=== %s (line ~%d) ===' % (k, s[:i].count('\n')))
        print(s[max(0,i-150):i+400])
        print()
