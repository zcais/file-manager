import io, sys, os, re
sys.stdout.reconfigure(encoding='utf-8')
base = r'C:\Users\10588\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\tauri-2.13.1'
# asset protocol 的 scope 逻辑在 protocol/asset.rs 与 scope/mod.rs——找权限标识符
t = io.open(os.path.join(base, 'src', 'protocol', 'asset.rs'), encoding='utf-8', errors='replace').read()
for m in re.finditer(r'"([^"]*asset[^"]*)"', t):
    print(m.group(1))
print('--- scope/mod.rs ---')
t2 = io.open(os.path.join(base, 'src', 'scope', 'mod.rs'), encoding='utf-8', errors='replace').read()
i = t2.find('asset')
print(t2[max(0,i-300):i+500])
