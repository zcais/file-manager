import io, sys, subprocess
sys.stdout.reconfigure(encoding='utf-8')
# CPU 采样：1.5 秒窗口两次
out = subprocess.run(['powershell', '-NoProfile', '-Command',
    "$p = Get-Process app-tauri; $c1 = $p.CPU; Start-Sleep -Milliseconds 1500; "
    "$p.Refresh(); $c2 = $p.CPU; "
    "'CPU delta: {0:N2}s over 1.5s => {1:N0}% of one core' -f ($c2-$c1), (($c2-$c1)/1.5*100); "
    "'Threads: ' + $p.Threads.Count; "
    "'WS: {0:N0}MB  Private: {1:N0}MB' -f ($p.WorkingSet64/1MB), ($p.PrivateMemorySize64/1MB)"],
    capture_output=True, text=True).stdout
sys.stdout.write(out)
log = io.open(r'C:\Users\10588\AppData\Local\filemanager\app.log', encoding='utf-8', errors='replace').read()
lines = log.splitlines()
sys.stdout.write('\n=== last 8 lines (raw) ===\n' + '\n'.join(lines[-8:]) + '\n')
