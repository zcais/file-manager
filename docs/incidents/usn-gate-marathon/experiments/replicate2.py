# -*- coding: utf-8 -*-
import subprocess, sys, os
sys.stdout.reconfigure(encoding='utf-8')
r = subprocess.run(['cmd','/c','chcp','65001','>nul','&','fsutil','file','queryfilenamebyid','D:\\','0x000100000009643B'], capture_output=True)
out = r.stdout.decode('utf-8')
lines = [l for l in out.splitlines() if ':\\' in l]
print('LINES:', lines)
line = lines[0]
# 复刻 Rust：trim() 后 trim_start_matches("\\?\")
p = line.trim().removeprefix('\\\\?\\')
print('P:', repr(p))
name = '附件3-3：数字化架构遵从度审查资料清单.docx'
full = p + '\\' + name
print('FULL:', repr(full))
print('exists:', os.path.exists(full), 'is_file:', os.path.isfile(full))
