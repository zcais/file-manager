import io, sys, glob
sys.stdout.reconfigure(encoding='utf-8')
base = r'C:\Users\10588\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\tauri-2.13.1'
# permissions 目录里找 asset protocol 相关
hits = []
import os
for root, dirs, files in os.walk(base + r'\permissions'):
    for f in files:
        if 'asset' in f.lower():
            hits.append(os.path.join(root, f))
for h in hits[:10]:
    print(h)
