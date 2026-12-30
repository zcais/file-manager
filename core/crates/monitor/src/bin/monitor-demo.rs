// T4 monitor 演示：枚举 D: MFT 建库存根 → 轮询 USN 增量 → 打印归并后的变更
// 用法：monitor-demo [秒数，默认 30]（需管理员：MFT 枚举要；READ_USN_JOURNAL 需 GENERIC_READ 卷句柄）
use std::collections::HashMap;
use std::time::{Duration, Instant};

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let root = "D:";
    println!("== T4 USN 增量监听演示（{root}\\ · {secs}s 窗口）==");
    match monitor::enable_manage_volume_privilege() {
        Ok(()) => println!("[priv] SeManageVolumePrivilege 已启用"),
        Err(1300) => println!("[priv] 令牌不含 SeManageVolumePrivilege（非管理员）"),
        Err(e) => println!("[priv] 启用失败 err={e}"),
    }

    // 门禁实测（2026-12）：READ 需要 GENERIC_READ 句柄（零特权句柄被拦 err=1）；
    // QUERY 被门禁拦时由 fsutil-fallback 兜底。GENERIC_READ 开卷需管理员。
    let h = match monitor::open_volume(root) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("打开卷失败 err={e}（READ 需管理员权限的 GENERIC_READ 句柄）");
            std::process::exit(2);
        }
    };

    // 1) 游标取当前值（演示从「现在」开始监听，不做历史回放）
    let js = match monitor::query_journal(h, root) {
        Ok(js) => js,
        Err(e) => {
            eprintln!("QUERY journal 失败 err={e}");
            std::process::exit(3);
        }
    };
    println!("journal=0x{:x} next_usn=0x{:x}", js.journal_id, js.next_usn);

    // 2) MFT 全量枚举建 FRN 库存根（路径重建的依赖；非管理员时降级跳过）
    let t0 = Instant::now();
    let mut frn_map: HashMap<u64, (u64, String, bool)> = HashMap::new();
    let h_admin = monitor::open_volume(root).ok();
    let n = match h_admin {
        Some(ha) => {
            let high = monitor::query_journal(ha, root).map(|s| s.next_usn).unwrap_or(0);
            match monitor::enum_mft(ha, high, &mut |frn, parent, name, is_dir| {
                if frn_map.len() < 5_000_000 {
                    frn_map.insert(frn, (parent, String::from_utf16_lossy(name), is_dir));
                }
            }) {
                Ok(_) => frn_map.len(),
                Err(_) => 0,
            }
        }
        None => 0,
    };
    if n > 0 {
        println!("库存根：{} 项 · {:.1}s", n, t0.elapsed().as_secs_f64());
    } else {
        println!("（无管理员令牌或环境拦截：跳过库存根，路径重建输出 FRN 而非全路径）");
    }
    if let Some(ha) = h_admin {
        monitor::close_handle(ha);
    }

    // 3) 轮询增量：500ms 间隔，打印归并语义的变更
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut js = js;
    let mut total = 0usize;
    println!("--- 监听中（在 {root}\\ 里创建/修改/删除/重命名文件试试）---");
    while Instant::now() < deadline {
        match monitor::read_changes(h, &js, 500) {
            Ok((changes, next_usn)) => {
                js.next_usn = next_usn;
                for c in &changes {
                    println!("[{:>7.1}s] {:?}", t0.elapsed().as_secs_f64(), c);
                }
                total += changes.len();
            }
            Err(e) => {
                eprintln!("READ_USN 失败 err={e}");
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    monitor::close_handle(h);
    println!("--- 结束：共 {total} 条变更 ---");
}
