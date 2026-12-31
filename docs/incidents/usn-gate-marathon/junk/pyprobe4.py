import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
i = s.find('let e_idx = self.frn_idx[i].1 as usize;')
j = s.find('fn name_of')
sys.stdout.write('=== rename body ===\n' + s[i:j] + '\n=== END ===\n')
