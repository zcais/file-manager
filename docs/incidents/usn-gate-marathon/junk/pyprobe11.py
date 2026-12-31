import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\web\src-tauri\src\main.rs', encoding='utf-8', newline='').read().replace('\r\n', '\n')
# 找 swap：finalize 后装回主状态的代码（"swapping state" 附近）
i = s.find('swapping state')
print(s[max(0,i-700):i+600])
