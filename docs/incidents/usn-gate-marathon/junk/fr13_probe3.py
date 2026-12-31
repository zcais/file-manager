import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\views\SearchView.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
i = s.find('命中')
print(s[max(0,i-500):i+400])
