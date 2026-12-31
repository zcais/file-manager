import sqlite3, os
db = os.path.join(os.environ['LOCALAPPDATA'], 'filemanager', 'versions', 'versions.db')
c = sqlite3.connect(db)
cols = [r[1] for r in c.execute('PRAGMA table_info(versions)')]
print('versions cols:', cols)
print('=== recent versions ===')
sel = 'select id,snapshot_id,rel_path,size' + (',trigger' if 'trigger' in cols else '') + ' from versions order by id desc limit 8'
for r in c.execute(sel):
    print(' ver:', r)
print('=== path clusters ===')
for r in c.execute('select rel_path, count(*) c from versions group by rel_path order by c desc limit 6'):
    print(' path:', r)
print('blobs:', c.execute('select count(*) from blobs').fetchone()[0])
