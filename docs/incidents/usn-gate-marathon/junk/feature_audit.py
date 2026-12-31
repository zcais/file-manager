import io, sys
sys.stdout.reconfigure(encoding='utf-8')
for f, keys in [
    (r'D:\文件管理系统\web\src\views\DedupeView.vue', ['dedupeScan', 'dedupeLinkGroup', 'mock']),
    (r'D:\文件管理系统\web\src\views\TaskView.vue', ['initialTasks', 'invoke', 'api.']),
    (r'D:\文件管理系统\web\src\views\VersionView.vue', ['versionListFiles', 'versionRestore', 'mock']),
    (r'D:\文件管理系统\web\src\views\SearchView.vue', ['ContentPreview', 'preview']),
]:
    try:
        s = io.open(f, encoding='utf-8', errors='replace').read()
    except OSError as e:
        print(f, 'ERR', e); continue
    name = f.split('\\')[-1]
    for k in keys:
        i = s.find(k)
        print('%-16s %-18s -> %s' % (name, k, 'FOUND ~line %d' % s[:i].count('\n') if i >= 0 else 'missing'))
    print()
