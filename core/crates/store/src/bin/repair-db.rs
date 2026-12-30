// 多卷离线重建索引库（repair-db）：与 Tauri 壳 rebuild_index 同逻辑，但独立进程执行，
// 用于修复坏库后替换主库。用法：repair-db <db_path> <volA;volB>（如 repair-db D:\x.db "D:;C:"）
// 需管理员（MFT ENUM 要 GENERIC_READ 卷句柄）。
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("用法：repair-db <db_path> <volA;volB>");
        std::process::exit(2);
    }
    let db_path = args[1].clone();
    let vols: Vec<String> = args[2]
        .split([';', ','])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    match monitor::enable_manage_volume_privilege() {
        Ok(()) => println!("[priv] SeManageVolumePrivilege 已启用"),
        Err(e) => println!("[priv] 启用失败 err={e}（将尝试直接开卷）"),
    }

    let t0 = Instant::now();
    let store = match store::Store::open(&db_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("DB 打开失败：{e}");
            std::process::exit(3);
        }
    };
    let mut grand = 0usize;
    for root in &vols {
        let vid = match store.ensure_volume(root) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("卷 {root} 注册失败：{e}");
                std::process::exit(4);
            }
        };
        let vol_root = format!("{}\\", root.trim_end_matches(['\\', ':']));
        let mut buf: Vec<store::Row> = Vec::with_capacity(50_000);
        let r = monitor::build_inventory(
            &vol_root,
            &[],
            |row| {
                buf.push(store::Row {
                    frn: row.frn,
                    parent_frn: row.parent_frn,
                    name: row.name,
                    is_dir: row.is_dir,
                    size: row.size,
                    mtime: row.mtime,
                });
                if buf.len() >= 50_000 {
                    let _ = store.bulk_insert(vid, &buf, 10_000);
                    buf.clear();
                }
            },
            &mut |n, msg| println!("[{root}] {msg}"),
        );
        // 卷边界 flush（修复点：残留行属于当前卷）
        if !buf.is_empty() {
            let _ = store.bulk_insert(vid, &buf, 10_000);
            buf.clear();
        }
        match r {
            Ok((route, n)) => {
                grand += n;
                println!("[{root}] done n={n} route={route}");
            }
            Err(e) => {
                eprintln!("卷 {root} 建库失败：{e}");
                std::process::exit(5);
            }
        }
    }
    println!("all volumes done n={grand} in {:.1}s -> {db_path}", t0.elapsed().as_secs_f64());
}
