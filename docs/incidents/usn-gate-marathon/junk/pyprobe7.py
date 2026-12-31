import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
# excludes_get/set 的持久化模式 + rebuild_index 里 MemoryIndex::new() 附近
i = s.find('fn excludes_set')
print('=== excludes_set (persistence pattern) ===')
print(s[i:i+900])
print('=== rebuild_index idx init ===')
j = s.find('MemoryIndex::new()')
print(s[max(0,j-600):j+200])
