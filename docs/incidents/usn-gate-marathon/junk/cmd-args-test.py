# -*- coding: utf-8 -*-
import subprocess, sys
sys.stdout.reconfigure(encoding='utf-8')
# 模拟 Rust Command::new("cmd").args(["/c","chcp","65001",">nul","&","fsutil",...]) 的散参数形式
r = subprocess.run(['cmd', '/c', 'chcp', '65001', '>nul', '&', 'fsutil', 'file', 'queryfilenamebyid', 'D:\\', '0x010000000ab536'], capture_output=True)
print('rc:', r.returncode)
print('out utf8:', r.stdout.decode('utf-8', errors='replace').strip()[:100])
print('err utf8:', r.stderr.decode('utf-8', errors='replace').strip()[:80])
