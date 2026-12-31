import io, sys, subprocess
sys.stdout.reconfigure(encoding='utf-8')
out = subprocess.run(['powershell', '-NoProfile', '-Command',
    "$p = Get-Process app-tauri; $c1 = $p.CPU; Start-Sleep -Milliseconds 1500; "
    "$p.Refresh(); $c2 = $p.CPU; "
    "'CPU: {0:N0}% of one core  Threads: {1}' -f (($c2-$c1)/1.5*100), $p.Threads.Count; "
    "'building: ' + (Get-Item \"$env:LOCALAPPDATA\\filemanager\\index.db.building\" -ErrorAction SilentlyContinue).Length"],
    capture_output=True, text=True).stdout
sys.stdout.write(out)
