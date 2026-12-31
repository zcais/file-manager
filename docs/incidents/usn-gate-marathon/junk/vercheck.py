# -*- coding: utf-8 -*-
import sqlite3, os, sys
sys.stdout.reconfigure(encoding='utf-8')
p = os.path.expandvars(r'%LOCALAPPDATA%\filemanager\versions\versions.db')
c = sqlite3.connect(p)
print('snapshots:', c.execute('SELECT id, trigger, file_count FROM snapshots').fetchall())
print('versions:', c.execute('SELECT id, snapshot_id, abs_path, size FROM versions').fetchall())
log = os.path.expandvars(r'%LOCALAPPDATA%\filemanager\app.log')
for line in open(log, encoding='utf-8', errors='replace').read().splitlines():
    if 'version' in line.lower():
        print('LOG:', line)
