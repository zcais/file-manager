import io, sys
sys.stdout.reconfigure(encoding='utf-8')
log = io.open(r'C:\Users\10588\AppData\Local\filemanager\app.log', encoding='utf-8', errors='replace').read()
lines = log.splitlines()
sys.stdout.write('=== last 25 lines ===\n' + '\n'.join(lines[-25:]) + '\n')
# 是否有 panic 关键字
hits = [l for l in lines if 'panic' in l.lower() or 'error' in l.lower() or 'abort' in l.lower()]
sys.stdout.write('=== panic/error lines ===\n' + ('\n'.join(hits[-10:]) if hits else '(none)') + '\n')
