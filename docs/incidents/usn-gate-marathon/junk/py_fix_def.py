import io, sys
sys.stdout.reconfigure(encoding='utf-8')
p = r'D:\文件管理系统\temp_script\py_idx_patch2.py'
s = io.open(p, encoding='utf-8').read()
s = s.replace("def rep('f1', tag, old, new):", "def rep(tag, old, new):")
# 去掉重复 tag（f1 被注入两次的情况：rep('f1', 'f1', ）
s = s.replace("rep('f1', 'f1', ", "rep('f1', ")
io.open(p, 'w', encoding='utf-8').write(s)
print('def fixed')
