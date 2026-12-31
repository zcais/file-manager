# -*- coding: utf-8 -*-
import subprocess, sys
sys.stdout.reconfigure(encoding='utf-8')
# chcp 65001 后 fsutil 输出是否变 UTF-8
r = subprocess.run('cmd /c chcp 65001 >nul & fsutil file queryfilenamebyid D:\\ 0x010000000ab536',
                   capture_output=True)
print('stdout bytes:', r.stdout[:80])
try:
    print('as utf8:', r.stdout.decode('utf-8').strip())
except Exception as e:
    print('utf8 fail:', e)
try:
    print('as gbk :', r.stdout.decode('gbk').strip())
except Exception as e:
    print('gbk fail:', e)
