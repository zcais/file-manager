// T2 spike：FSCTL_ENUM_USN_DATA 枚举 MFT → 内存索引 → 命令行检索
// 用法：spike-usn <卷根如 D:\> [-i]
//   无 -i：建库 + 内置基准检索后退出；-i：建库后进入检索 REPL

use rayon::prelude::*;
use std::io::{self, Write};
use std::time::Instant;

// ---------- Win32 FFI（kernel32 裸声明，spike 阶段不引 windows crate） ----------
type HANDLE = *mut core::ffi::c_void;
type DWORD = u32;
type BOOL = i32;
const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
const GENERIC_READ: DWORD = 0x8000_0000;
const FILE_SHARE_READ: DWORD = 1;
const FILE_SHARE_WRITE: DWORD = 2;
const FILE_SHARE_DELETE: DWORD = 4;
const OPEN_EXISTING: DWORD = 3;
const FILE_FLAG_BACKUP_SEMANTICS: DWORD = 0x0200_0000;

// 输出流 = USN_RECORD_V2 数组：RecordLength(4) Major(2) Minor(2) FRN(8) ParentFRN(8) Usn(8)
// TimeStamp(8) Reason(4) SourceInfo(4) SecurityId(4) FileAttributes(4) FileNameLength(2) FileNameOffset(2) = 60 字节头
const REC_HEADER: usize = 60;
const ATTR_DIR: u32 = 0x0000_0010;
// CTL_CODE(0x09 /*FILE_DEVICE_FILE_SYSTEM*/, 44 /*ENUM_USN_DATA*/, METHOD_BUFFERED, FILE_ANY_ACCESS)
const FSCTL_ENUM_USN_DATA: DWORD = 0x0009_00b0;
const FSCTL_READ_USN_JOURNAL: DWORD = 0x0009_00bb; // 功能号 46
// CTL_CODE(0x09, 36 /*QUERY_USN_JOURNAL*/, METHOD_BUFFERED, FILE_ANY_ACCESS) —— 无需管理员
const FSCTL_QUERY_USN_JOURNAL: DWORD = 0x0009_0090;
// CTL_CODE(0x09, 38 /*CREATE_USN_JOURNAL*/, METHOD_BUFFERED, FILE_ANY_ACCESS) —— 需要管理员
const FSCTL_CREATE_USN_JOURNAL: DWORD = 0x0009_0098;

#[repr(C)]
struct MftEnumDataV0 {
    StartFileReferenceNumber: u64,
    Major: DWORD,
    Minor: DWORD,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        lpfilename: *const u16,
        dwdesiredaccess: DWORD,
        dwsharemode: DWORD,
        lpsecurityattributes: *mut core::ffi::c_void,
        dwcreationdisposition: DWORD,
        dwflagsandattributes: DWORD,
        htemplatefile: HANDLE,
    ) -> HANDLE;
    fn DeviceIoControl(
        hdevice: HANDLE,
        dwiocontrolcode: DWORD,
        lpinbuffer: *mut core::ffi::c_void,
        ninbuffersize: DWORD,
        lpoutbuffer: *mut core::ffi::c_void,
        noutbuffersize: DWORD,
        lpbytesreturned: *mut DWORD,
        loverlapped: *mut core::ffi::c_void,
    ) -> BOOL;
    fn CloseHandle(hobject: HANDLE) -> BOOL;
    fn GetLastError() -> DWORD;
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn open_volume(root: &str) -> HANDLE {
    let path = to_wide(&format!("\\\\.\\{}", root.trim_end_matches('\\')));
    let h = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        let err = unsafe { GetLastError() };
        if err == 5 {
            eprintln!("错误：拒绝访问（错误码 5）——枚举 MFT 需要管理员权限运行。");
        } else {
            eprintln!("错误：打开卷失败（错误码 {err}）");
        }
        std::process::exit(2);
    }
    h
}

/// 紧凑文件记录（千万级预算：每条 24 字节；size 下沉 SQLite，架构决策）
#[derive(Clone)]
struct Entry {
    frn: u64,
    parent: u64,
    name_off: u32,
    name_len: u16,
    is_dir: bool,
}

/// 内存索引：名字 arena + 记录表 + FRN 映射（排序数组+二分，12B/条；HashMap 同职责实测 ~36B/条）
/// starts 为检索瘦列（u32 偏移，4B/条）：检索只触碰 starts+names（~195MB），绕开 229MB 的 entries 元数据列
struct Index {
    names: Vec<u8>,
    entries: Vec<Entry>,
    frn_pairs: Vec<(u64, u32)>,
    starts: Vec<u32>,
}

impl Index {
    fn new() -> Self {
        Self {
            names: Vec::with_capacity(64 << 20),
            entries: Vec::with_capacity(1 << 20),
            frn_pairs: Vec::with_capacity(1 << 21),
            starts: Vec::with_capacity(1 << 21),
        }
    }
    fn add(&mut self, frn: u64, parent: u64, name: &[u16], is_dir: bool) {
        let off = self.names.len() as u32;
        let bytes = String::from_utf16_lossy(name).into_bytes();
        self.names.extend_from_slice(&bytes);
        self.entries.push(Entry {
            frn,
            parent,
            name_off: off,
            name_len: (self.names.len() - off as usize) as u16,
            is_dir,
        });
        self.frn_pairs.push((frn, self.entries.len() as u32 - 1));
        self.starts.push(off);
    }
    /// 建库收尾：FRN 数组排序；补 starts 末尾哨兵（检索用 starts[i+1]，需 n+1 项）
    fn finalize(&mut self) {
        self.frn_pairs.sort_unstable();
        self.starts.push(self.names.len() as u32);
    }
    fn lookup_frn(&self, frn: u64) -> Option<usize> {
        let pos = self.frn_pairs.partition_point(|&(f, _)| f < frn);
        if pos < self.frn_pairs.len() && self.frn_pairs[pos].0 == frn {
            Some(self.frn_pairs[pos].1 as usize)
        } else {
            None
        }
    }
    fn name_of(&self, i: usize) -> &str {
        let e = &self.entries[i];
        std::str::from_utf8(&self.names[e.name_off as usize..(e.name_off + e.name_len as u32) as usize])
            .unwrap_or("?")
    }
}

/// journal 自检：QUERY err=1 = journal 不存在（ERROR_INVALID_FUNCTION 是文档化的缺失语义）
/// 缺失时自动创建（需管理员）；失败给出 fsutil 手动命令
unsafe fn ensure_journal(h: HANDLE, root: &str) {
    let mut returned: DWORD = 0;
    let mut qout = [0u8; 64];
    let ok = DeviceIoControl(
        h,
        FSCTL_QUERY_USN_JOURNAL,
        std::ptr::null_mut(),
        0,
        qout.as_mut_ptr() as *mut core::ffi::c_void,
        64,
        &mut returned,
        std::ptr::null_mut(),
    );
    if ok != 0 {
        let jid = u64::from_le_bytes(qout[..8].try_into().unwrap());
        let next = u64::from_le_bytes(qout[8..16].try_into().unwrap());
        println!("USN journal：已启用（id=0x{jid:x} next={next}）");
        return;
    }
    let err = GetLastError();
    if err != 1 {
        println!("USN journal 查询失败（错误码 {err}）——继续尝试枚举。");
        return;
    }
    println!("USN journal 不存在（err=1）——正在创建（128MB / 16MB）...");
    #[repr(C)]
    struct CreateUsnJournalData {
        maximum_size: u64,
        allocation_delta: u64,
    }
    let cud = CreateUsnJournalData {
        maximum_size: 134_217_728,
        allocation_delta: 16_777_216,
    };
    let ok = DeviceIoControl(
        h,
        FSCTL_CREATE_USN_JOURNAL,
        &cud as *const CreateUsnJournalData as *mut core::ffi::c_void,
        std::mem::size_of::<CreateUsnJournalData>() as DWORD,
        std::ptr::null_mut(),
        0,
        &mut returned,
        std::ptr::null_mut(),
    );
    if ok == 0 {
        let e2 = GetLastError();
        println!("创建失败（错误码 {e2}）——请以管理员运行本程序，或手动执行：");
        println!("  fsutil usn createjournal m=134217728 a=16777216 {root}");
        std::process::exit(3);
    }
    println!("USN journal 创建成功。");
}

/// 解析一页 USN_RECORD_V2 输出流（起始 8 字节为续传游标），返回新游标
unsafe fn parse_v2_records(buf: &[u8], idx: &mut Index) -> u64 {
    let mut p = 8usize;
    while p + REC_HEADER <= buf.len() {
        let rec_len = u32::from_le_bytes(buf[p..p + 4].try_into().unwrap()) as usize;
        if rec_len == 0 || rec_len < REC_HEADER {
            break;
        }
        let frn = u64::from_le_bytes(buf[p + 8..p + 16].try_into().unwrap());
        let parent = u64::from_le_bytes(buf[p + 16..p + 24].try_into().unwrap());
        let attrs = u32::from_le_bytes(buf[p + 52..p + 56].try_into().unwrap());
        let name_bytes = u16::from_le_bytes(buf[p + 56..p + 58].try_into().unwrap()) as usize;
        let name_off = u16::from_le_bytes(buf[p + 58..p + 60].try_into().unwrap()) as usize;
        let end = p + name_off + name_bytes;
        if name_bytes > 0 && end <= buf.len() {
            let n_chars = name_bytes / 2;
            let name = std::slice::from_raw_parts(
                buf.as_ptr().add(p + name_off) as *const u16,
                n_chars,
            );
            idx.add(
                frn & 0x0000_FFFF_FFFF_FFFF,
                parent,
                name,
                attrs & ATTR_DIR != 0,
            );
        }
        p += rec_len;
    }
    u64::from_le_bytes(buf[..8].try_into().unwrap())
}

/// 全量枚举：FSCTL_ENUM_USN_DATA 直接读 MFT
fn build_index(root: &str) -> (Index, f64) {
    let h = open_volume(root);
    unsafe { ensure_journal(h, root) };
    let t0 = Instant::now();

    let mut idx = Index::new();

    let mut med = MftEnumDataV0 {
        StartFileReferenceNumber: 0,
        Major: 2,
        Minor: 0,
    };
    const OUT_CAP: usize = 16 << 20; // 16MB 输出缓冲，减少 syscall 次数
    let mut out = vec![0u8; OUT_CAP];
    let mut returned: DWORD = 0;

    unsafe {
        loop {
            let ok = DeviceIoControl(
                h,
                FSCTL_ENUM_USN_DATA,
                &mut med as *mut _ as *mut core::ffi::c_void,
                std::mem::size_of::<MftEnumDataV0>() as DWORD,
                out.as_mut_ptr() as *mut core::ffi::c_void,
                OUT_CAP as DWORD,
                &mut returned,
                std::ptr::null_mut(),
            );
            if ok == 0 {
                if idx.entries.is_empty() {
                    let err = GetLastError();
                    eprintln!("错误：FSCTL_ENUM_USN_DATA 失败（错误码 {err}）");
                }
                break;
            }
            if returned <= 8 {
                break; // 枚举完毕
            }
            med.StartFileReferenceNumber =
                parse_v2_records(&out[..returned as usize], &mut idx);
        }
        CloseHandle(h);
    }

    idx.finalize();
    let elapsed = t0.elapsed();
    (idx, elapsed.as_secs_f64())
}

/// ASCII 不区分大小写的无分配子串匹配（非 ASCII 字节原样比较，中文安全）
fn contains_ci(hay: &[u8], needle_lower: &[u8]) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if hay.len() < needle_lower.len() {
        return false;
    }
    'outer: for i in 0..=(hay.len() - needle_lower.len()) {
        for (j, &n) in needle_lower.iter().enumerate() {
            if hay[i + j].to_ascii_lowercase() != n {
                continue 'outer;
            }
        }
        return true;
    }
    false
}

/// 并行子串检索：瘦列扫描 + 原子配额早停（达 limit 后全部线程的匹配短路返回）
/// 结果为「先命中者」（并行序不确定）——spike/列表场景足够，产品期再演进分页策略
fn search(idx: &Index, query: &str, limit: usize) -> (Vec<usize>, f64) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let ql: Vec<u8> = query.to_lowercase().into_bytes();
    let t = Instant::now();
    let names = &idx.names;
    let starts = &idx.starts;
    let quota = AtomicUsize::new(limit);
    let collected = std::sync::Mutex::new(Vec::with_capacity(limit));
    (0..idx.entries.len()).into_par_iter().for_each(|i| {
        // 逐条配额检查（热点查询 5ms 的关键：满额即全线跳过；Relaxed 读在 x86 上是一次普通加载）
        if quota.load(Ordering::Relaxed) == 0 {
            return;
        }
        let name = &names[starts[i] as usize..starts[i + 1] as usize];
        if contains_ci(name, &ql) && quota.fetch_sub(1, Ordering::Relaxed) > 0 {
            collected.lock().unwrap().push(i);
        }
    });
    let mut hits = collected.into_inner().unwrap();
    hits.sort_unstable();
    (hits, t.elapsed().as_secs_f64() * 1000.0)
}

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
    let args: Vec<String> = std::env::args().collect();
    // 启用 SeManageVolumePrivilege：QUERY/ENUM/CREATE 系 FSCTL 需要特权「已启用」而非仅「持有」。
    // 这就是 fsutil 永远成功而其他进程失败的根源——fsutil 启动时启用令牌中的全部特权。
    match monitor::enable_manage_volume_privilege() {
        Ok(()) => println!("[priv] SeManageVolumePrivilege 已启用"),
        Err(1300) => println!("[priv] 令牌不含 SeManageVolumePrivilege（非管理员，READ 之外将受限）"),
        Err(e) => println!("[priv] 启用失败 err={e}（继续执行）"),
    }
    if args.len() < 2 {
        eprintln!("用法：spike-usn <卷根> [-i]");
        std::process::exit(1);
    }
    // --probe：无管理员自诊断。QUERY 应成功；ENUM 非管理员应得错误码 5（=控制码被系统识别）
    if args.len() >= 2 && args[1] == "--probe" {
        for root in ["C:\\", "D:\\"] {
            let h = open_volume(root);
            unsafe {
                let mut returned: DWORD = 0;
                let mut qout = [0u8; 64];
                let ok = DeviceIoControl(
                    h,
                    FSCTL_QUERY_USN_JOURNAL,
                    std::ptr::null_mut(),
                    0,
                    qout.as_mut_ptr() as *mut core::ffi::c_void,
                    64,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                if ok != 0 {
                    let jid = u64::from_le_bytes(qout[..8].try_into().unwrap());
                    println!("{root} QUERY ok: journalId=0x{jid:x}");
                } else {
                    println!("{root} QUERY failed err={}", GetLastError());
                }
                let mut med = MftEnumDataV0 { StartFileReferenceNumber: 0, Major: 2, Minor: 0 };
                let mut out = vec![0u8; 65536];
                let ok = DeviceIoControl(
                    h,
                    FSCTL_ENUM_USN_DATA,
                    &mut med as *mut _ as *mut core::ffi::c_void,
                    std::mem::size_of::<MftEnumDataV0>() as DWORD,
                    out.as_mut_ptr() as *mut core::ffi::c_void,
                    out.len() as DWORD,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                println!(
                    "{root} ENUM => {} (expect 5 without admin; 1 = bad FSCTL)",
                    if ok != 0 { "OK".to_string() } else { format!("err={}", GetLastError()) }
                );
                CloseHandle(h);
            }
        }
        return;
    }

    // --rdbypass：直接用已知 journal id 调 READ（绕过被拒的 QUERY）
    if args.len() >= 2 && args[1] == "--rdbypass" {
        println!("== --rdbypass: READ 直调（journal id 来自 fsutil readjournal） ==");
        let jid: u64 = args.get(2).map(|s| {
            if let Some(hex) = s.strip_prefix("0x") { u64::from_str_radix(hex, 16).unwrap_or(0) } else { s.parse().unwrap_or(0) }
        }).unwrap_or(0);
        if jid == 0 {
            println!("用法: --rdbypass 0x<journal_id>  (fsutil usn queryjournal C: 查看)");
            return;
        }
        unsafe {
            for root in ["C:\\", "D:\\"] {
                let h = open_volume(root);
                if h == INVALID_HANDLE_VALUE {
                    println!("{root} open err={}", GetLastError());
                    continue;
                }
                #[repr(C)]
                struct ReadUsnJournalData { StartUsn: u64, ReasonMask: u32, BytesToWaitFor: u32, Timeout: u64, BytesToWaitForForReadProc: usize, UsnJournalId: u64 }
                let mut arg = ReadUsnJournalData { StartUsn: 0, ReasonMask: 0xFFFFFFFF, BytesToWaitFor: 0, Timeout: 0, BytesToWaitForForReadProc: 0, UsnJournalId: jid };
                let mut returned: DWORD = 0;
                let mut out = vec![0u8; 65536];
                let ok = DeviceIoControl(
                    h,
                    FSCTL_READ_USN_JOURNAL,
                    &mut arg as *mut _ as *mut core::ffi::c_void,
                    std::mem::size_of::<ReadUsnJournalData>() as DWORD,
                    out.as_mut_ptr() as *mut core::ffi::c_void,
                    out.len() as DWORD,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                println!(
                    "{root} READ(jid=0x{jid:x}) => {}",
                    if ok != 0 { format!("OK next_usn={} bytes={}", u64::from_le_bytes(out[..8].try_into().unwrap()), returned) } else { format!("err={}", GetLastError()) }
                );
                CloseHandle(h);
            }
        }
        return;
    }

    // --volg：卷 GUID 路径打开对照（fsutil 可能走 \\?\Volume{guid}\ 而非盘符路径）
    if args.len() >= 2 && args[1] == "--volg" {
        println!("== --volg: 卷 GUID 路径 + QUERY ==");
        unsafe {
            // 先用 25 号拿 Volume GUID（GET_NTFS_VOLUME_DATA 不给 GUID，改用 GetVolumeNameForVolumeMountPointW）
            #[link(name = "kernel32")]
            extern "system" {
                fn GetVolumeNameForVolumeMountPointW(
                    mount: *const u16, buf: *mut u16, len: DWORD,
                ) -> i32;
            }
            for root in ["C:\\", "D:\\"] {
                let r = to_wide(root);
                let mut guid = [0u16; 128];
                let ok = GetVolumeNameForVolumeMountPointW(r.as_ptr(), guid.as_mut_ptr(), 128);
                if ok == 0 {
                    println!("{root} get-guid err={}", GetLastError());
                    continue;
                }
                let end = guid.iter().position(|&c| c == 0).unwrap_or(128);
                let guid_str: String = String::from_utf16_lossy(&guid[..end]);
                println!("{root} guid={guid_str}");
                // 卷设备必须去掉尾反斜杠（带反斜杠指向 FS 根，CreateFile 得 err=3）
                let open_form = guid_str.trim_end_matches('\\').to_string();
                println!("{root} open-form={open_form}");
                let hw = to_wide(&open_form);
                let h = CreateFileW(
                    hw.as_ptr(),
                    GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    std::ptr::null_mut(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                );
                if h == INVALID_HANDLE_VALUE {
                    println!("{root} open-guid err={}", GetLastError());
                    continue;
                }
                let mut returned: DWORD = 0;
                let mut qout = [0u8; 64];
                let okq = DeviceIoControl(
                    h,
                    FSCTL_QUERY_USN_JOURNAL,
                    std::ptr::null_mut(),
                    0,
                    qout.as_mut_ptr() as *mut core::ffi::c_void,
                    64,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                println!(
                    "{root} QUERY-guid => {}",
                    if okq != 0 { format!("OK journalId=0x{:x}", u64::from_le_bytes(qout[..8].try_into().unwrap())) } else { format!("err={}", GetLastError()) }
                );
                CloseHandle(h);
            }
        }
        return;
    }

    // --open：路径形态对照实验（定位 CreateFileW 句柄问题）
    if args.len() >= 2 && args[1] == "--open" {
        for form in ["\\\\.\\C:", "\\\\.\\C:\\", "\\\\.\\C"] {
            let path = to_wide(form);
            let h = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null_mut(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    std::ptr::null_mut(),
                )
            };
            if h == INVALID_HANDLE_VALUE {
                println!("{form} => open err={}", unsafe { GetLastError() });
                continue;
            }
            unsafe {
                let mut returned: DWORD = 0;
                let mut qout = [0u8; 64];
                let ok = DeviceIoControl(
                    h,
                    FSCTL_QUERY_USN_JOURNAL,
                    std::ptr::null_mut(),
                    0,
                    qout.as_mut_ptr() as *mut core::ffi::c_void,
                    64,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                println!(
                    "{form} => open OK, QUERY {}",
                    if ok != 0 { "OK".to_string() } else { format!("err={}", GetLastError()) }
                );
                CloseHandle(h);
            }
        }
        return;
    }

    // --matrix：CreateFileW 参数矩阵实验（定位句柄参数问题）
    if args.len() >= 2 && args[1] == "--matrix" {
        let cases: [(&str, DWORD, DWORD, DWORD); 6] = [
            ("flags=BACKUP", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, FILE_FLAG_BACKUP_SEMANTICS),
            ("flags=0", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, 0),
            ("flags=NOBUF", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, 0x2000_0000),
            ("access=GENWR", 0x4000_0000, FILE_SHARE_READ | FILE_SHARE_WRITE, 0),
            ("access=READ+DEL", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, 0),
            ("flags=SEQ_SCAN", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, 0x0000_0004),
        ];
        for (name, acc, shr, flg) in cases {
            let path = to_wide("\\\\.\\D:");
            let h = unsafe {
                CreateFileW(path.as_ptr(), acc, shr, std::ptr::null_mut(), OPEN_EXISTING, flg, std::ptr::null_mut())
            };
            if h == INVALID_HANDLE_VALUE {
                println!("{name} => open err={}", unsafe { GetLastError() });
                continue;
            }
            unsafe {
                let mut returned: DWORD = 0;
                let mut qout = [0u8; 64];
                let ok = DeviceIoControl(
                    h,
                    FSCTL_QUERY_USN_JOURNAL,
                    std::ptr::null_mut(),
                    0,
                    qout.as_mut_ptr() as *mut core::ffi::c_void,
                    64,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                println!(
                    "{name} => QUERY {}",
                    if ok != 0 { format!("OK id=0x{:x}", u64::from_le_bytes(qout[..8].try_into().unwrap())) } else { format!("err={}", GetLastError()) }
                );
                CloseHandle(h);
            }
        }
        return;
    }

    // --route：路由×控制码矩阵（区分「USN 专项拦截」vs「卷 FSCTL 全面拦截」，并测试目录句柄直达路由）
    if args.len() >= 2 && args[1] == "--route" {
        const FSCTL_IS_VOLUME_MOUNTED: DWORD = 0x0009_0028; // fsctl 10，无害
        const FSCTL_GET_NTFS_VOLUME_DATA: DWORD = 0x0009_0064; // fsctl 25，无害
        unsafe fn ctl_result(h: HANDLE, code: DWORD, out: *mut u8, out_len: DWORD) -> String {
            let mut returned: DWORD = 0;
            let ok = DeviceIoControl(
                h,
                code,
                std::ptr::null_mut(),
                0,
                out as *mut core::ffi::c_void,
                out_len,
                &mut returned,
                std::ptr::null_mut(),
            );
            if ok != 0 {
                "OK".to_string()
            } else {
                format!("err={}", GetLastError())
            }
        }
        let routes: [(&str, String, DWORD); 3] = [
            ("vol-focused \\\\.\\D:", "\\\\.\\D:".to_string(), 0),
            ("dir-direct D:\\", "D:\\".to_string(), FILE_FLAG_BACKUP_SEMANTICS),
            ("vol-focused \\\\.\\C:", "\\\\.\\C:".to_string(), 0),
        ];
        for (label, path, flags) in routes {
            let wpath = to_wide(&path);
            let h = unsafe {
                CreateFileW(
                    wpath.as_ptr(),
                    GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null_mut(),
                    OPEN_EXISTING,
                    flags,
                    std::ptr::null_mut(),
                )
            };
            if h == INVALID_HANDLE_VALUE {
                println!("{label} => open err={}", unsafe { GetLastError() });
                continue;
            }
            unsafe {
                let mut buf = [0u8; 256];
                let mounted = ctl_result(h, FSCTL_IS_VOLUME_MOUNTED, std::ptr::null_mut(), 0);
                let ntfsdata = ctl_result(h, FSCTL_GET_NTFS_VOLUME_DATA, buf.as_mut_ptr(), buf.len() as DWORD);
                let query = ctl_result(h, FSCTL_QUERY_USN_JOURNAL, buf.as_mut_ptr(), buf.len() as DWORD);
                println!("{label} => mounted={mounted} ntfsdata={ntfsdata} query_usn={query}");
                // 目录句柄路由若 QUERY 通过，追加验证 ENUM（非管理员预期 err=5=权限，OK=金钥匙）
                if query.starts_with("OK") {
                    let mut med = MftEnumDataV0 { StartFileReferenceNumber: 0, Major: 2, Minor: 0 };
                    let mut returned: DWORD = 0;
                    let ok = DeviceIoControl(
                        h,
                        FSCTL_ENUM_USN_DATA,
                        &mut med as *mut _ as *mut core::ffi::c_void,
                        std::mem::size_of::<MftEnumDataV0>() as DWORD,
                        buf.as_mut_ptr() as *mut core::ffi::c_void,
                        65536,
                        &mut returned,
                        std::ptr::null_mut(),
                    );
                    println!("{label} => ENUM {}", if ok != 0 { "OK(!!!)".to_string() } else { format!("err={}", GetLastError()) });
                }
                CloseHandle(h);
            }
        }
        return;
    }

    // --nt：绕过 kernel32 DeviceIoControl，直接 ntdll NtFsControlFile（区分用户态 Hook vs 内核层拦截）
    if args.len() >= 2 && args[1] == "--nt" {
        #[repr(C)]
        struct IoStatusBlock {
            status: i32,
            _pad: u32,
            information: usize,
        }
        #[link(name = "ntdll")]
        extern "system" {
            fn NtFsControlFile(
                filehandle: HANDLE,
                event: HANDLE,
                apcroutine: *mut core::ffi::c_void,
                apccontext: *mut core::ffi::c_void,
                iostatusblock: *mut IoStatusBlock,
                fscontrolcode: DWORD,
                inputbuffer: *mut core::ffi::c_void,
                inputbufferlength: DWORD,
                outputbuffer: *mut core::ffi::c_void,
                outputbufferlength: DWORD,
            ) -> i32;
        }
        for root in ["C:\\", "D:\\"] {
            let h = open_volume(root);
            unsafe {
                let mut iosb = IoStatusBlock { status: 0, _pad: 0, information: 0 };
                let mut qout = [0u8; 64];
                let st = NtFsControlFile(
                    h,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut iosb,
                    FSCTL_QUERY_USN_JOURNAL,
                    std::ptr::null_mut(),
                    0,
                    qout.as_mut_ptr() as *mut core::ffi::c_void,
                    64,
                );
                if st >= 0 {
                    let jid = u64::from_le_bytes(qout[..8].try_into().unwrap());
                    println!("{root} NT-QUERY OK journalId=0x{jid:x}");
                } else {
                    println!("{root} NT-QUERY status=0x{:08X} (C0000001=INVALID_FUNCTION, C0000022=ACCESS_DENIED)", st as u32);
                }
                CloseHandle(h);
            }
        }
        return;
    }

    // --zero：access=0 打开卷（MSDN 对 QUERY_USN_JOURNAL 的推荐姿势，fsutil 内部同款）——测「按访问权分级拦截」假设
    if args.len() >= 2 && args[1] == "--zero" {
        let cases: [(&str, DWORD, DWORD); 3] = [
            ("acc=0 flags=0", 0, 0),
            ("acc=0 flags=BACKUP", 0, FILE_FLAG_BACKUP_SEMANTICS),
            ("acc=0 flags=SEQ", 0, 0x0000_0004),
        ];
        for (name, acc, flg) in cases {
            let path = to_wide("\\\\.\\D:");
            let h = unsafe {
                CreateFileW(path.as_ptr(), acc, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, std::ptr::null_mut(), OPEN_EXISTING, flg, std::ptr::null_mut())
            };
            if h == INVALID_HANDLE_VALUE {
                println!("{name} => open err={}", unsafe { GetLastError() });
                continue;
            }
            unsafe {
                let mut returned: DWORD = 0;
                let mut qout = [0u8; 64];
                let ok = DeviceIoControl(
                    h,
                    FSCTL_QUERY_USN_JOURNAL,
                    std::ptr::null_mut(),
                    0,
                    qout.as_mut_ptr() as *mut core::ffi::c_void,
                    64,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                print!("{name} => QUERY {}", if ok != 0 { format!("OK id=0x{:x}", u64::from_le_bytes(qout[..8].try_into().unwrap())) } else { format!("err={}", GetLastError()) });
                // access=0 下 ENUM：若过滤被绕过，非管理员应得 NTFS 的 err=5（权限）而非 err=1
                let mut med = MftEnumDataV0 { StartFileReferenceNumber: 0, Major: 2, Minor: 0 };
                let mut out = vec![0u8; 65536];
                let ok2 = DeviceIoControl(
                    h,
                    FSCTL_ENUM_USN_DATA,
                    &mut med as *mut _ as *mut core::ffi::c_void,
                    std::mem::size_of::<MftEnumDataV0>() as DWORD,
                    out.as_mut_ptr() as *mut core::ffi::c_void,
                    out.len() as DWORD,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                println!(" | ENUM {}", if ok2 != 0 { "OK(!!!)".to_string() } else { format!("err={}", GetLastError()) });
                CloseHandle(h);
            }
        }
        return;
    }

    // --selftest：合成 USN_RECORD_V2 数据验证解析逻辑（无需管理员，不受安全软件影响）
    if args.len() >= 2 && args[1] == "--selftest" {
        let mut idx = Index::new();
        let mut buf: Vec<u8> = vec![0u8; 8]; // 页首游标占位
        let mk = |buf: &mut Vec<u8>, frn: u64, parent: u64, dir: bool, name: &[u16]| {
            let attrs = if dir { ATTR_DIR } else { 0x20 };
            let start = buf.len();
            buf.extend_from_slice(&0u32.to_le_bytes()); // RecordLength 占位
            buf.extend_from_slice(&2u16.to_le_bytes()); // Major
            buf.extend_from_slice(&0u16.to_le_bytes()); // Minor
            buf.extend_from_slice(&frn.to_le_bytes()); // FRN @8
            buf.extend_from_slice(&parent.to_le_bytes()); // ParentFRN @16
            buf.extend_from_slice(&0i64.to_le_bytes()); // Usn @24
            buf.extend_from_slice(&0i64.to_le_bytes()); // TimeStamp @32
            buf.extend_from_slice(&0u32.to_le_bytes()); // Reason @40
            buf.extend_from_slice(&0u32.to_le_bytes()); // SourceInfo @44
            buf.extend_from_slice(&0u32.to_le_bytes()); // SecurityId @48
            buf.extend_from_slice(&attrs.to_le_bytes()); // FileAttributes @52
            buf.extend_from_slice(&((name.len() * 2) as u16).to_le_bytes()); // NameLength @56
            buf.extend_from_slice(&(REC_HEADER as u16).to_le_bytes()); // NameOffset @58
            assert_eq!(buf.len() - start, REC_HEADER);
            for w in name {
                buf.extend_from_slice(&w.to_le_bytes());
            }
            let rec_len = (buf.len() - start) as u32;
            buf[start..start + 4].copy_from_slice(&rec_len.to_le_bytes());
        };
        mk(&mut buf, 111, 222, false, &"hello.txt".encode_utf16().collect::<Vec<u16>>());
        let long_cn: Vec<u16> = "汉".encode_utf16().collect::<Vec<u16>>().repeat(100);
        mk(&mut buf, 333, 444, true, &long_cn); // 100 汉字 → UTF-8 300 字节，压测 u16 长度
        let cursor = unsafe { parse_v2_records(&buf, &mut idx) };
        println!("selftest: entries={} (expect 2) cursor_zero={}", idx.entries.len(), cursor == 0);
        let e0 = &idx.entries[0];
        println!(
            "  rec1: frn={} parent={} dir={} name={:?} len={} (expect 9)",
            e0.frn, e0.parent, e0.is_dir, idx.name_of(0), e0.name_len
        );
        let e1 = &idx.entries[1];
        println!(
            "  rec2: frn={} parent={} dir={} name_len={} (expect 300)",
            e1.frn, e1.parent, e1.is_dir, e1.name_len
        );
        assert_eq!(idx.entries.len(), 2);
        assert_eq!(e0.name_len, 9);
        assert_eq!(e1.name_len, 300);
        assert!(e1.is_dir);
        println!("selftest PASS —— 解析逻辑验证通过");
        return;
    }

    // --bench [millions]：合成 N 百万条记录压测（内存预算 + 检索延迟；无需管理员，免疫安全软件）
    if args.len() >= 2 && args[1] == "--bench" {
        let millions: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
        let n = millions * 1_000_000;
        println!("== 合成压测：{millions}M 条（检索延迟 + 内存预算） ==");
        let t0 = Instant::now();
        let mut idx = Index::new();
        idx.entries.reserve(n);
        idx.frn_pairs.reserve(n);
        idx.starts.reserve(n + 1);
        idx.names.reserve(n * 16);
        const SEGS: [&str; 16] = ["项目","方案","会议","报告","数据","备份","最终","草稿","客户","合同","日志","设计","验收","总结","计划","归档"];
        const EXTS: [&str; 8] = [".docx",".pdf",".xlsx",".jpg",".png",".txt",".zip",".csv"];
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        for i in 0..n {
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
            let bytes = name.as_bytes();
            let off = idx.names.len() as u32;
            idx.names.extend_from_slice(bytes);
            let frn = 256 + (i as u64) * 2;
            idx.entries.push(Entry {
                frn,
                parent: 256 + (((seed >> 8) as usize) % (n / 13 + 1)) as u64 * 2,
                name_off: off,
                name_len: bytes.len() as u16,
                is_dir: i % 11 == 0,
            });
            idx.frn_pairs.push((frn, i as u32));
            idx.starts.push(off);
        }
        idx.finalize();
        let names_mb = idx.names.len() as f64 / 1048576.0;
        let entries_mb = (idx.entries.len() * std::mem::size_of::<Entry>()) as f64 / 1048576.0;
        let frn_mb = idx.frn_pairs.len() as f64 * 12.0 / 1048576.0;
        let starts_mb = idx.starts.len() as f64 * 4.0 / 1048576.0;
        println!(
            "建库：{} 条 · {:.1}s",
            fmt(n),
            t0.elapsed().as_secs_f64()
        );
        println!(
            "内存：names {names_mb:.0}MB + entries {entries_mb:.0}MB（{}B/条）+ frn映射≈{frn_mb:.0}MB + 瘦列≈{starts_mb:.0}MB = 索引合计≈{:.0}MB（预算 ≤800MB）",
            std::mem::size_of::<Entry>(),
            names_mb + entries_mb + frn_mb + starts_mb
        );
        unsafe {
            #[repr(C)]
            struct Pmc {
                cb: DWORD,
                page_fault: DWORD,
                peak_wset: usize,
                wset: usize,
                _rest: [usize; 10],
            }
            #[link(name = "psapi")]
            extern "system" {
                fn GetCurrentProcess() -> HANDLE;
                fn GetProcessMemoryInfo(h: HANDLE, p: *mut core::ffi::c_void, cb: DWORD) -> BOOL;
            }
            let mut pm = Pmc { cb: std::mem::size_of::<Pmc>() as DWORD, page_fault: 0, peak_wset: 0, wset: 0, _rest: [0; 10] };
            if GetProcessMemoryInfo(GetCurrentProcess(), &mut pm as *mut Pmc as *mut core::ffi::c_void, pm.cb) != 0 {
                println!("进程工作集：{:.0}MB（峰值 {:.0}MB）", pm.wset as f64 / 1048576.0, pm.peak_wset as f64 / 1048576.0);
            }
        }
        // FRN 二分查找验证：1000 次随机存在 FRN
        let tl = Instant::now();
        let mut found = 0;
        for k in 0..1000u64 {
            let f = 256 + ((k * 937) % n as u64) * 2;
            if idx.lookup_frn(f).is_some() {
                found += 1;
            }
        }
        println!("FRN 二分查找 1000 次：{} 命中 · {:.2}ms", found, tl.elapsed().as_secs_f64() * 1000.0);
        for q in [".docx", "报告", "最终方案", "xzqv9", "archive-plan-data"] {
            let mut best = f64::MAX;
            let mut hits = 0;
            for _ in 0..3 {
                let (h, ms) = search(&idx, q, 200);
                best = best.min(ms);
                hits = h.len();
            }
            println!("检索 {q:?}: {} 命中 · 最快 {best:.2}ms", fmt(hits));
        }
        return;
    }

    let root = args[1].clone();
    let interactive = args.iter().any(|a| a == "-i");

    println!("== T2 spike：MFT 全量枚举（{root}）==");
    println!("build: fsctl_enum=0x{:06X} rec_hdr=60B", FSCTL_ENUM_USN_DATA);
    let (idx, secs) = build_index(&root);
    let n = idx.entries.len();
    let dirs = idx.entries.iter().filter(|e| e.is_dir).count();
    println!(
        "建库完成：{} 项（目录 {}）· {:.1}s · names {:.0}MB · entries {:.0}MB · frn 映射 {:.0}MB",
        fmt(n),
        fmt(dirs),
        secs,
        idx.names.len() as f64 / 1048576.0,
        (idx.entries.len() * std::mem::size_of::<Entry>()) as f64 / 1048576.0,
        idx.frn_pairs.len() as f64 * 12.0 / 1048576.0
    );

    if !interactive {
        for q in [".dll", "报告", ".docx", "windows", "zzz-no-hit"] {
            let (hits, ms) = search(&idx, q, 200);
            println!("检索 {q:?}: {} 命中 · {ms:.2}ms", fmt(hits.len()));
        }
        return;
    }

    let stdin = io::stdin();
    loop {
        print!("search> ");
        io::stdout().flush().ok();
        let mut line = String::new();
        if stdin.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let q = line.trim();
        if q.is_empty() {
            break;
        }
        let (hits, ms) = search(&idx, q, 200);
        println!("  {} 命中 · {ms:.2}ms", fmt(hits.len()));
        for i in hits.iter().take(15) {
            println!("    {}", idx.name_of(*i));
        }
    }
}
