import io, sys
sys.stdout.reconfigure(encoding='utf-8')
log = io.open(r'C:\Users\10588\AppData\Local\filemanager\app.log', encoding='utf-8', errors='replace').read()
lines = log.splitlines()
# 本会话（pid 42468）启动后的 monitor 行
starts = [i for i, l in enumerate(lines) if 'pid=42468' in l]
if starts:
    seg = lines[starts[0]:]
    mons = [l for l in seg if 'monitor: started' in l]
    print('monitor lines since 42468:', len(mons))
    for m in mons:
        print(' ', m)
    # 是否有 panic
    panics = [l for l in seg if 'PANIC' in l]
    print('panics:', len(panics))
