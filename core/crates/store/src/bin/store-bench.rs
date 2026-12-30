// T3 store 压测：千万级写入吞吐 / 流式读取 / 游标持久化 / 增量 upsert-delete
use std::time::Instant;
use store::Row;

fn fmt(n: usize) -> String {
    n.to_string()
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(|c| String::from_utf8_lossy(c).to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn main() {
    let db = "store-bench.db";
    let _ = std::fs::remove_file(db);
    let _ = std::fs::remove_file(format!("{db}-wal"));
    let _ = std::fs::remove_file(format!("{db}-shm"));

    let t_all = Instant::now();
    let s = store::Store::open(db).expect("open");
    let vol = s.ensure_volume("D:\\").expect("vol");
    println!("== T3 store 压测（10,000,000 行）==");

    // 批量写入（合成数据，同 spike bench 的名字生成器）
    let t0 = Instant::now();
    const SEGS: [&str; 16] = ["项目","方案","会议","报告","数据","备份","最终","草稿","客户","合同","日志","设计","验收","总结","计划","归档"];
    const EXTS: [&str; 8] = [".docx",".pdf",".xlsx",".jpg",".png",".txt",".zip",".csv"];
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    const BATCH: usize = 50_000;
    const N: usize = 10_000_000;
    let mut written = 0usize;
    let mut buf: Vec<Row> = Vec::with_capacity(BATCH);
    for i in 0..N {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let nseg = 1 + ((seed >> 60) as usize) % 3;
        let mut name = String::with_capacity(24);
        for k in 0..nseg {
            name.push_str(SEGS[((seed >> (k * 11)) & 0xF) as usize % SEGS.len()]);
        }
        if seed & 0x7 == 0 {
            name.push_str(&(((seed >> 24) % 900) as usize).to_string());
        }
        name.push_str(EXTS[((seed >> 40) & 0x7) as usize]);
        buf.push(Row {
            frn: 256 + (i as u64) * 2,
            parent_frn: 256 + (((seed >> 8) as usize) % (N / 13 + 1)) as u64 * 2,
            name,
            is_dir: i % 11 == 0,
            size: (seed & 0xFFFF_FFFF) as u64,
            mtime: 1_700_000_000 + (seed & 0x7FFF) as u64,
        });
        if buf.len() == BATCH {
            s.bulk_insert(vol, &buf, BATCH).expect("bulk");
            written += buf.len();
            buf.clear();
        }
    }
    if !buf.is_empty() {
        s.bulk_insert(vol, &buf, BATCH).expect("bulk");
        written += buf.len();
    }
    let insert_secs = t0.elapsed().as_secs_f64();
    println!(
        "写入：{} 行 · {:.1}s（{:.0} 行/s）",
        fmt(written),
        insert_secs,
        written as f64 / insert_secs
    );

    let cnt = s.count(vol).expect("count");
    println!("COUNT：{} 行（{:.2}s）", fmt(cnt as usize), Instant::now().elapsed().as_secs_f64() - insert_secs);

    // 流式读取（冷启动路径）
    let t1 = Instant::now();
    let mut n_read = 0usize;
    let mut name_bytes = 0usize;
    s.iter_all(vol, |r| {
        n_read += 1;
        name_bytes += r.name.len();
    })
    .expect("iter");
    let read_secs = t1.elapsed().as_secs_f64();
    println!(
        "流式读取：{} 行 · {:.1}s（名字 {:?} 字节——验证数据完整性）",
        fmt(n_read),
        read_secs,
        fmt(name_bytes)
    );

    // 游标持久化
    s.set_cursor(vol, 0x01db_99fd_eb6c_f4c5, 0x5b66_ab78).expect("cursor");
    let (jid, usn) = s.cursor(vol).expect("cursor get");
    println!(
        "游标：journal=0x{jid:x} next_usn=0x{usn:x} {}",
        if jid == 0x01db_99fd_eb6c_f4c5 && usn == 0x5b66_ab78 { "（往返一致 ✅）" } else { "（不一致 ❌）" }
    );

    // 增量 upsert / delete
    let t2 = Instant::now();
    for i in 0..1000u64 {
        s.upsert(vol, &Row {
            frn: 900_000_000 + i,
            parent_frn: 256,
            name: format!("增量测试_{i}.tmp"),
            is_dir: false,
            size: i * 13,
            mtime: 1_800_000_000,
        })
        .expect("upsert");
    }
    let ups_secs = t2.elapsed().as_secs_f64();
    let t3 = Instant::now();
    let mut deleted = 0usize;
    for i in 0..1000u64 {
        deleted += s.delete(vol, 900_000_000 + i).expect("delete");
    }
    println!(
        "增量：1000 次 upsert {:.2}s（单行 {}）· 1000 次 delete {} 行 {:.2}s",
        ups_secs,
        if ups_secs > 0.0 { format!("{:.0} 行/s", 1000.0 / ups_secs) } else { "n/a".to_string() },
        deleted,
        t3.elapsed().as_secs_f64()
    );

    let cnt2 = s.count(vol).expect("count2");
    println!(
        "收尾：COUNT={cnt2}（应为 {}）· 总耗时 {:.1}s · db 文件见 core\\store-bench.db",
        fmt(cnt2 as usize),
        t_all.elapsed().as_secs_f64()
    );
}
