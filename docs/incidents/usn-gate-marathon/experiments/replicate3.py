# -*- coding: utf-8 -*-
import subprocess, sys, os
sys.stdout.reconfigure(encoding='utf-8')
r = subprocess.run(['cmd','/c','chcp','65001','>nul','&','fsutil','file','queryfilenamebyid','D:\\','0x000100000009643B'], capture_output=True)
line = [l for l in r.stdout.decode('utf-8').splitlines() if ':\\' in l][0]
p = line.strip().removeprefix('\\\\?\\')
name = '附件3-3：数字化架构遵从度审查资料清单.docx'
full = p + '\\' + name
print('P:', repr(p))
print('FULL:', repr(full))
print('is_file:', os.path.isfile(full))
