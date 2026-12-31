import io, sys
sys.stdout.reconfigure(encoding='utf-8')
p = r'D:\文件管理系统\temp_script\py_idx_patch2.py'
s = io.open(p, encoding='utf-8').read()
calls = ['f1', 'f2', 'f3', 'f4', 'f5', 'f6', 'f7', 'f8']
out = []
i = 0
k = 0
while True:
    j = s.find('rep(', i)
    if j < 0:
        out.append(s[i:])
        break
    out.append(s[i:j])
    out.append('rep(%r, ' % calls[k] if k < len(calls) else 'rep(')
    k += 1
    i = j + 4
io.open(p, 'w', encoding='utf-8').write(''.join(out))
print('tagged', k, 'calls')
