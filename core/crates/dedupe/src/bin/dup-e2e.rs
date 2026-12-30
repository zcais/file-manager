// 去重 E2E：构造真实重复文件树 → 三阶段扫描 → 硬链接化 → 链接数/内容/防护全验证
use dedupe::{hardlink_group, scan};
use std::fs;
use std::path::{Path, PathBuf};

fn nlinks(p: &Path) -> u32 {
    #[repr(C)]
    struct FileTime {
        lo: u32,
        hi: u32,
    }
    // x64 实测：该结构 8 字节对齐（attrs 后有 4 字节填充），nNumberOfLinks@40
    #[repr(C)]
    struct Info {
        attrs: u32,
        _pad: u32,
        creation: FileTime,
        access: FileTime,
        write: FileTime,
        size_hi: u32,
        size_lo: u32,
        links: u32,
        idx_hi: u32,
        idx_lo: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            sa: *mut std::ffi::c_void,
            disp: u32,
            flags: u32,
            tmpl: *mut std::ffi::c_void,
        ) -> isize;
        fn GetFileInformationByHandle(h: isize, info: *mut u8) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // GENERIC_READ=0x80000000, FILE_SHARE_ALL=7, OPEN_EXISTING=3, FILE_FLAG_BACKUP_SEMANTICS=0x02000000
    let h = unsafe {
        CreateFileW(w.as_ptr(), 0x8000_0000, 7, std::ptr::null_mut(), 3, 0x0200_0000, std::ptr::null_mut())
    };
    if h == -1 {
        return 0;
    }
    let mut info: Info = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(h, &mut info as *mut Info as *mut u8) };
    unsafe { CloseHandle(h) };
    if ok == 0 {
        return 0;
    }
    info.links
}

fn main() {
    println!("== dedupe E2E：扫描→分组→硬链接化→防护 ==");
    let d: PathBuf = std::env::temp_dir().join(format!("dup-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("docs")).unwrap();
    fs::create_dir_all(d.join("pics")).unwrap();

    // 场景：①大文件双副本（1MB，测全量哈希）②小文本三副本 ③唯一文件 ④空文件
    let big = vec![0xABu8; 1024 * 1024];
    fs::write(d.join("docs/report-v1.bin"), &big).unwrap();
    fs::write(d.join("pics/report-copy.bin"), &big).unwrap();
    let txt = b"meeting notes duplicated";
    fs::write(d.join("notes-a.txt"), txt).unwrap();
    fs::write(d.join("docs/notes-b.txt"), txt).unwrap();
    fs::write(d.join("pics/notes-c.txt"), txt).unwrap();
    fs::write(d.join("unique.bin"), vec![0x11u8; 5000]).unwrap();
    fs::write(d.join("empty.txt"), b"").unwrap();

    let roots = vec![d.clone()];
    let rep = scan(&roots, &mut |phase, n| println!("  阶段 {phase}: {n}")).unwrap();
    println!(
        "扫描：{} 文件 / {} 组重复 / 哈希流量 {:.1} MB / {:.2}s",
        rep.scanned,
        rep.groups.len(),
        rep.bytes_hashed as f64 / 1048576.0,
        rep.seconds
    );
    assert_eq!(rep.groups.len(), 2, "期望 2 组（1MB bin ×2 + txt ×3），实际 {}", rep.groups.len());
    let txt_group = rep.groups.iter().find(|g| g.paths.len() == 3).expect("txt 三副本组");
    let big_group = rep.groups.iter().find(|g| g.size == 1024 * 1024).expect("1MB 组");
    println!("组校验 ✅：txt×3 + 1MB bin×2；唯一文件与空文件已排除");

    // 硬链接化 txt 组：保留字典序第一，其余两条建链（防护基线随扫描结果携带）
    let keep = &txt_group.paths[0];
    let r = hardlink_group(keep, &txt_group.paths[1..]);
    assert!(r.failed.is_empty(), "硬链接化失败：{:?}", r.failed);
    println!("硬链接化 ✅：{} 条（keep={}）", r.linked.len(), keep.path.display());
    for p in &txt_group.paths {
        let n = nlinks(&p.path);
        println!("  {} → 硬链接数 {n}", p.path.display());
        assert_eq!(n, 3, "三条路径应共享同一文件（链接数=3）");
    }

    // 防护验证：基线随扫描结果携带；原地改写 big 副本 → 必须拒绝
    let dup_big = big_group.paths[1].path.clone();
    let mut mutated = big.clone();
    mutated[0] = 0xFF;
    fs::write(&dup_big, &mutated).unwrap();
    let r2 = hardlink_group(&big_group.paths[0], &big_group.paths[1..]);
    assert_eq!(r2.linked.len(), 0, "原地改写的文件不允许被链接化");
    assert_eq!(r2.failed.len(), 1);
    assert_eq!(fs::read(&dup_big).unwrap()[0], 0xFF, "改写内容必须原样保留");
    println!("原地写防护 ✅：扫描后改写的文件被拒绝且内容保全");

    // 清理：temp 目录中无 linktmp 残留
    let leftovers: Vec<String> = fs::read_dir(&d)
        .unwrap()
        .chain(fs::read_dir(d.join("docs")).unwrap())
        .chain(fs::read_dir(d.join("pics")).unwrap())
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.contains("linktmp"))
        .collect();
    assert!(leftovers.is_empty(), "临时链接残留：{leftovers:?}");
    println!("无临时残留 ✅");
    let _ = fs::remove_dir_all(&d);
    println!("E2E PASS —— 扫描/链接化/防护全链路验证通过");
}
