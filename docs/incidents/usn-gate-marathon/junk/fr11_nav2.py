import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src\App.vue', encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
i = s.find('viewComponents')
print(s[i:i+500])
j = s.find('el-menu-item index="settings"')
print(s[max(0,j-400):j+200])
