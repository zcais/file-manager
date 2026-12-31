# -*- coding: utf-8 -*-
import sqlite3, os, sys, time, subprocess
sys.stdout.reconfigure(encoding='utf-8')
p = os.path.expandvars(r'%LOCALAPPDATA%\filemanager\index.db')
def cursor():
    c = sqlite3.connect(p)
    # 游标表名未知，找带 usn/journal 列的表
    tabs = [r[0] for r in c.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()]
    for t in tabs:
        cols = [r[1] for r in c.execute('PRAGMA table_info([%s])' % t).fetchall()]
        if 'next_usn' in cols:
            row = c.execute('SELECT journal_id, next_usn FROM [%s]' % t).fetchone()
            c.close()
            return t, row
    c.close()
    return None, None
print('before:', cursor())
open(r'D:\文件管理系统\temp_files\ver-e2e-live.txt', 'w').write('cursor probe %s' % time.time())
time.sleep(6)
print('after :', cursor())
