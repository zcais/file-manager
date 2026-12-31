# -*- coding: utf-8 -*-
import subprocess, sys
sys.stdout.reconfigure(encoding='utf-8')
# 复刻 Rust 钩子的精确调用（cmd /c chcp 65001 >nul & fsutil ...）
r = subprocess.run(['cmd', '/c', 'chcp', '65001', '>nul', '&', 'fsutil', 'file',
                    'queryfilenamebyid', 'D:\\', '0x000100000009643B'], capture_output=True)
print('rc:', r.returncode)
print('out:', r.stdout.decode('utf-8', errors='replace').strip()[:120])
print('err:', r.stderr.decode('utf-8', errors='replace').strip()[:120])
