import io, sys, os
sys.stdout.reconfigure(encoding='utf-8')
base = r'C:\Users\10588\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\tauri-2.13.1'
print('exists:', os.path.isdir(base))
for entry in os.listdir(base)[:20]:
    print(' ', entry)
# 找 asset 关键字在权限/安全相关文件
print('\n--- grep asset_protocol in core tauri src ---')
for root, dirs, files in os.walk(os.path.join(base, 'src')):
    for f in files:
        if f.endswith('.rs'):
            t = io.open(os.path.join(root, f), encoding='utf-8', errors='replace').read()
            if 'asset_protocol' in t or 'asset-protocol' in t:
                print(os.path.join(root, f))
