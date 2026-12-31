import sqlite3, os
c = sqlite3.connect(os.path.join(os.environ['LOCALAPPDATA'], 'filemanager', 'index.db'))
print('mnt name rows:', c.execute("select count(*) from files where name='mnt'").fetchone()[0])
for r in c.execute("select frn,parent_frn,name,attrs from files where name='mnt'"):
    print('mnt row:', r)
# 3416878244698259456 这种巨型 size 是 int64 溢出特征——检查异常 size 行
print('size>1e15:', c.execute('select count(*) from files where size>1000000000000000').fetchone()[0])
for r in c.execute('select frn,name,size from files where size>1000000000000000 limit 5'):
    print('bigsize:', r)
