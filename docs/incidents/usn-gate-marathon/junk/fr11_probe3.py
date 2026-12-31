import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\core\crates\store\src\lib.rs', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
i = s.find('fn list_children_counts')
print(s[i:i+900])
