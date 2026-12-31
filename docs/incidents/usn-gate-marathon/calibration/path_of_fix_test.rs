// path_of 新旧逻辑对比（数据取自真实索引库：两单\惠民\06-4200054734\06-4200054734.pdf）
// 编译：rustc temp_script\path_of_fix_test.rs -o temp_script\path_of_fix_test.exe && 运行
#[derive(Clone, Copy)]
struct Entry {
    parent: u64,
    name: &'static str,
}

fn find(entries: &[(u64, Entry)], frn: u64) -> Option<Entry> {
    entries.iter().find(|(f, _)| *f == frn).map(|(_, e)| *e)
}

// 旧逻辑：终止时当前节点名不 push → 顶层目录名丢失
fn path_of_old(entries: &[(u64, Entry)], frn: u64) -> Option<String> {
    let mut parts = Vec::new();
    let mut cur = frn;
    for _ in 0..64 {
        let e = find(entries, cur)?;
        if e.parent == cur || e.parent == 0 || e.parent == 5 {
            break;
        }
        parts.push(e.name.to_string());
        cur = e.parent;
    }
    parts.reverse();
    Some(parts.join("\\"))
}

// 新逻辑：终止时当前节点（顶层目录）名 push 进路径
fn path_of_new(entries: &[(u64, Entry)], frn: u64) -> Option<String> {
    let mut parts = Vec::new();
    let mut cur = frn;
    for _ in 0..64 {
        let e = find(entries, cur)?;
        let at_root = e.parent == cur || e.parent == 0 || e.parent == 5;
        parts.push(e.name.to_string());
        if at_root {
            break;
        }
        cur = e.parent;
    }
    parts.reverse();
    Some(parts.join("\\"))
}

fn main() {
    // 合成 FRN（walk 降级路线，取自 index.db 实测值）
    let entries: Vec<(u64, Entry)> = vec![
        (0x26, Entry { parent: 0, name: "两单" }),
        (0x1b81d, Entry { parent: 0x26, name: "惠民" }),
        (0x1b850, Entry { parent: 0x1b81d, name: "06-4200054734" }),
        (0x1b84b, Entry { parent: 0x1b850, name: "06-4200054734.pdf" }),
    ];
    let pdf = 0x1b84b;
    let old = path_of_old(&entries, pdf).unwrap();
    let new = path_of_new(&entries, pdf).unwrap();
    println!("旧逻辑: D:\\{}", old);
    println!("新逻辑: D:\\{}", new);
    assert_eq!(old, r"惠民\06-4200054734\06-4200054734.pdf");
    assert_eq!(new, r"两单\惠民\06-4200054734\06-4200054734.pdf");
    // 顶层目录自身也要能出全路径（新逻辑不丢第一段）
    assert_eq!(path_of_new(&entries, 0x26).unwrap(), "两单");
    println!("PASS");
}
