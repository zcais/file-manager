# -*- coding: utf-8 -*-
import sqlite3, os, sys
sys.stdout.reconfigure(encoding='utf-8')
p = os.path.expandvars(r'%LOCALAPPDATA%\filemanager\versions\versions.db')
c = sqlite3.connect(p)
print('snapshots:', c.execute('SELECT id, trigger, file_count, skipped FROM snapshots ORDER BY id DESC LIMIT 6').fetchall())
print('ver-e2e-live versions:', c.execute("SELECT id, snapshot_id, size FROM versions WHERE abs_path LIKE '%ver-e2e-live%' ORDER BY id DESC LIMIT 4").fetchall())
log = os.path.expandvars(r'%LOCALAPPDATA%\filemanager\app.log')
for line in open(log, encoding='utf-8', errors='replace').read().splitlines()[-40:]:
    if 'auto snapshot' in line or 'fsutil miss' in line or 'version:' in line:
        print('LOG:', line)
