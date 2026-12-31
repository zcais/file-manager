import io, sys
sys.stdout.reconfigure(encoding='utf-8')
log = io.open(r'C:\Users\10588\AppData\Local\filemanager\app.log', encoding='utf-8', errors='replace').read()
lines = log.splitlines()
starts = [i for i, l in enumerate(lines) if 'pid=35772' in l]
if starts:
    seg = lines[starts[0]:]
    mons = [l for l in seg if 'monitor: started' in l]
    print('monitors since 35772:', len(mons))
    for m in mons:
        print(' ', m)
    panics = [l for l in seg if 'PANIC' in l]
    print('panics:', len(panics))
else:
    print('start line not found')
