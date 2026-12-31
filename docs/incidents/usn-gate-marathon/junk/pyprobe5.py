import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
for probe in ['py_full: Vec<u8>', 'fn set_pinyin', 'fn pinyin_of', 'let mut name_s', 'let py_ok =', 'let pslot =']:
    i = s.find(probe)
    print('%-24s -> %s' % (probe, ('line ~%d' % s[:i].count('\n')) if i >= 0 else 'MISSING'))
