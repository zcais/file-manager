import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\core\crates\store\src\lib.rs', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
# 找 list_children_with_counts / Row 定义 / CREATE TABLE
for k in ['CREATE TABLE', 'fn list_children_with_counts', 'pub struct Row', 'fn list_children(']:
    i = s.find(k)
    if i >= 0:
        print('=== %s (line ~%d) ===' % (k, s[:i].count('\n')))
        print(s[i:i+800])
        print()
