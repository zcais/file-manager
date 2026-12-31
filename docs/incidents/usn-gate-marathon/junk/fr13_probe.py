import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\views\SearchView.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
print('len:', len(s))
# 表格定义与选择相关
for k in ['el-table', 'selection', '@selection-change', 'row-click', 'deleteToTrash', 'toolbar']:
    i = s.find(k)
    print('%-20s -> %s' % (k, ('line ~%d' % s[:i].count('\n')) if i >= 0 else 'missing'))
# 打印表格开头
i = s.find('<el-table')
print(s[i:i+500])
