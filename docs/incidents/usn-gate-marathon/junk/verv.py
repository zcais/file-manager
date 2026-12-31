import sqlite3, os
db = os.path.join(os.environ['LOCALAPPDATA'], 'filemanager', 'versions', 'versions.db')
c = sqlite3.connect(db)
print('=== snapshots ===')
for r in c.execute('select id, taken_at, trigger, file_count, total_bytes from snapshots order by id desc limit 5'):
    print(' snap:', r)
print('=== files (versioned) ===')
for r in c.execute('select id, snapshot_id, rel_path, size, trigger from versions order by id desc limit 8'):
    print(' ver:', r)
print('=== distinct paths ===')
for r in c.execute('select rel_path, count(*) from versions group by rel_path order by count(*) desc limit 5'):
    print(' path:', r)
print('=== blobs ===')
print(' blobs:', c.execute('select count(*) from blobs').fetchone()[0], 'bytes:', c.execute('select sum(size) from blobs').fetchone()[0])
print('=== trash ===')
try:
    print(' trash:', c.execute('select count(*) from trash').fetchone()[0])
except Exception as e:
    print(' trash table:', e)
