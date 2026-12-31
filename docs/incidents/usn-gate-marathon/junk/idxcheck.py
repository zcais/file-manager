# -*- coding: utf-8 -*-
import sqlite3, os, sys
sys.stdout.reconfigure(encoding='utf-8')
c = sqlite3.connect(os.path.expandvars(r'%LOCALAPPDATA%\filemanager\index.db'))
print('idx hits:', c.execute("SELECT count(*) FROM files WHERE name LIKE '%mon-alive%' OR name LIKE '%ver-e2e%'").fetchone()[0])
print('idx total:', c.execute('SELECT count(*) FROM files').fetchone()[0])
