import io, sys
sys.stdout.reconfigure(encoding='utf-8')
# 1. 全局建库状态的结构（App.vue provide）
s = io.open(r'D:\文件管理系统\web\src\App.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
for k in ['buildState', 'fs://rebuild-progress', 'rebuild-done', 'rebuild-error', 'fs://changed']:
    i = s.find(k)
    if i >= 0:
        print('=== %s (line ~%d) ===' % (k, s[:i].count('\n')))
        print(s[max(0,i-100):i+500])
        print()
# 2. mock/data 的 TaskItem 结构
m = io.open(r'D:\文件管理系统\web\src\mock\data.ts', encoding='utf-8', errors='replace').read()
j = m.find('TaskItem')
print('=== TaskItem type ===')
print(m[max(0,j-100):j+400])
