import io, sys, os
sys.stdout.reconfigure(encoding='utf-8')
base = r'C:\Users\10588\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\tauri-2.13.1'
perm_dir = os.path.join(base, 'permissions')
print('perm dir exists:', os.path.isdir(perm_dir))
if os.path.isdir(perm_dir):
    for root, dirs, files in os.walk(perm_dir):
        rel = os.path.relpath(root, perm_dir)
        for f in files[:50]:
            print(os.path.join(rel, f) if rel != '.' else f)
