import io, sys, subprocess
sys.stdout.reconfigure(encoding='utf-8')
r = subprocess.run(['git', '-C', r'D:\文件管理系统', 'diff', 'core/crates/store/Cargo.toml'],
                   capture_output=True, text=True, encoding='utf-8', errors='replace')
sys.stdout.write('=== store/Cargo.toml diff ===\n' + (r.stdout or '')[:500] + '\n')
try:
    t = io.open(r'D:\文件管理系统\core\crates\store\src\bin\repair-db.rs', encoding='utf-8', errors='replace').read()
    sys.stdout.write('=== repair-db.rs (%d chars, first 600) ===\n' % len(t) + t[:600])
except OSError as e:
    sys.stdout.write('repair-db.rs: ' + str(e))
