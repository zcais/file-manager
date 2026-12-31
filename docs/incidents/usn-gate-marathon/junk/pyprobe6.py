import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
for probe in ['fn rebuild_index', 'MemoryIndex::new()', 'excludes.json', 'fn load_excludes', 'py_search', 'set_pinyin']:
    i = s.find(probe)
    print('%-22s -> %s' % (probe, ('line ~%d' % s[:i].count('\n')) if i >= 0 else 'MISSING'))
