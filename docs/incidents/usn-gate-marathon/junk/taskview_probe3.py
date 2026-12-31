import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\api.ts', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
for k in ['IndexStatus', 'SnapshotInfo']:
    i = s.find('interface ' + k)
    if i >= 0:
        print('=== %s ===' % k)
        print(s[i:s.find('}', i)+1])
        print()
