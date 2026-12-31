import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\views\SearchView.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
# script 头部（imports + refs）
i = s.find('<script setup')
print(s[i:i+900])
print('=== deleteToTrash area ===')
j = s.find('deleteToTrash')
print(s[max(0,j-300):j+500])
