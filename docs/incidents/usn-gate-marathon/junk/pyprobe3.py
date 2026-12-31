import io, sys
sys.stdout.reconfigure(encoding='utf-8')
s = io.open(r'D:\文件管理系统\temp_script\py_idx_patch2.py', encoding='utf-8').read()
i = s.find('APPLIED')
sys.stdout.write('=== around APPLIED ===\n' + s[max(0,i-50):i+500] + '\n=== first rep call ===\n')
j = s.find('rep(', i)
sys.stdout.write(s[j:j+200] + '\n')
