// USN 环境探针（FR-16 的命令行版）：用当前进程直接实测各 FSCTL 通道，打印三态判定。
// 用法：usn-diagnose [卷根，默认 D:]
fn main() {
    let root = std::env::args().nth(1).unwrap_or_else(|| "D:".into());
    println!("== USN 环境诊断（进程内实测）· {root}\\ ==");
    match monitor::enable_manage_volume_privilege() {
        Ok(()) => println!("[priv] SeManageVolumePrivilege 已启用"),
        Err(1300) => println!("[priv] 令牌不含 SeManageVolumePrivilege（非管理员）"),
        Err(e) => println!("[priv] 启用失败 err={e}（继续）"),
    }
    let d = monitor::diagnose_usn(&root);
    for p in &d.probes {
        println!(
            "  {:<14} {}  err={}",
            p.name,
            if p.ok { "通过" } else { "失败" },
            p.last_error
        );
    }
    println!("  READ(46) 直调   {}  err={}", if d.read_open { "通过" } else { "失败" }, d.read_error);
    println!("  fsutil 兜底     {}", if d.fsutil_ok { "可用" } else { "未用到/不可用" });
    println!("verdict = {}", d.verdict);
}
