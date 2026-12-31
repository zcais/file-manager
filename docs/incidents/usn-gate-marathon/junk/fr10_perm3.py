import io, sys, os
sys.stdout.reconfigure(encoding='utf-8')
base = r'C:\Users\10588\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\tauri-2.13.1'
perm_dir = os.path.join(base, 'permissions')
for root, dirs, files in os.walk(perm_dir):
    for f in files:
        p = os.path.join(root, f)
        t = io.open(p, encoding='utf-8', errors='replace').read()
        if 'asset' in t.lower():
            print('---', p)
            # 打印 asset 相关行
            for line in t.splitlines():
                if 'asset' in line.lower():
                    print('   ', line.strip()[:120])
