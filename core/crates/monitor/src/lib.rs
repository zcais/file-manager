// T4 USN 增量监听：FSCTL_READ_USN_JOURNAL 游标循环 + Reason 分类 + FRN 路径重建
// 卷打开与 USN 系 FSCTL 走 windows crate 导入面（裸 kernel32 FFI 的 IAT 被系统 USN 门禁拦截，2026-12-30 E6/E10 实证）
use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_CREATION_DISPOSITION, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ,
    FILE_SHARE_MODE,
};
use windows::Win32::System::IO::DeviceIoControl;

type DWORD = u32;
type BOOL = i32;
const INVALID_HANDLE_VALUE: HANDLE = HANDLE(-1isize as *mut c_void);

/// windows crate API 失败时取底层 Win32 错误码（保持本模块 DWORD 错误语义）
fn last_win32_error() -> DWORD {
    let e = windows::core::Error::from_thread();
    (e.code().0 & 0xFFFF) as DWORD
}

const FILE_SHARE_READ: DWORD = 1;
const FILE_SHARE_WRITE: DWORD = 2;
const OPEN_EXISTING: DWORD = 3;

// FSCTL 控制码用 windows crate 官方常量（此前手写 0x90090/0x900B0 是错的——真实值
// QUERY=0x900F4 / ENUM=0x900B3 / READ=0x90200，错误控制码被内核拒为 err=1，
// 历史上被误判为「USN 门禁拦截」；2026-12-30 E18/E22 对照实证）
use windows::Win32::System::Ioctl::{FSCTL_ENUM_USN_DATA, FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_USN_JOURNAL};

const REC_HEADER: usize = 60;
const ATTR_DIR: u32 = 0x0000_0010;

// USN_REASON 位（文档化值；过滤策略按产品需求三类分）
const R_FILE_CREATE: u32 = 0x0000_0100; // USN_REASON_FILE_CREATE
const R_FILE_DELETE: u32 = 0x0000_0200; // USN_REASON_FILE_DELETE
const R_RENAME_NEW: u32 = 0x0000_0001; // USN_REASON_RENAME_NEW_NAME
const R_RENAME_OLD: u32 = 0x0000_0002; // USN_REASON_RENAME_OLD_NAME
const R_DATA_TRUNCATION: u32 = 0x0000_0040; // USN_REASON_DATA_TRUNCATION
const R_DATA_OVERWRITE: u32 = 0x0000_0040; // USN_REASON_DATA_OVERWRITE
const R_DATA_EXTEND: u32 = 0x0000_0080; // USN_REASON_DATA_EXTEND
const R_CLOSE: u32 = 0x8000_0000; // USN_REASON_CLOSE（写完成标志）

#[repr(C)]
struct ReadUsnJournalData {
    start_usn: u64,
    reason_mask: u32,
    _pad: u32,
    bytes_to_wait_for: u64,
    timeout: u64,
    _pad2: u64,
}
const _: fn() = || {
    let _ = std::mem::size_of::<ReadUsnJournalData>(); // 布局保留参考（实际读取走 read_changes 内的 Rud）
};

// CloseHandle / GetLastError 保留裸 FFI（非 USN 门禁判据；FSCTL 必须走上面的 windows crate 导入）
#[link(name = "kernel32")]
extern "system" {
    fn CloseHandle(hobject: HANDLE) -> BOOL;
    fn GetLastError() -> DWORD;
}

/// 真实 FRN → 绝对路径（OpenFileById + GetFinalPathNameByHandleW）。
/// USN 监听报真实 FRN，而 walk 建库的内存索引用合成 FRN（0x8000 高位）——两个编号域不通，
/// 自动快照钩子解析路径必须走系统级「按 ID 打开」，不能依赖内存索引。
pub fn path_by_frn(root: &str, frn: u64) -> Option<String> {
    // FILE_ID_DESCRIPTOR 实布局（x64，24 字节）：dwSize@0 + Type@4 + union@8（LARGE_INTEGER 8B / FILE_ID_128 16B）
    #[repr(C)]
    struct FileIdDescriptor {
        dw_size: u32,
        ty: u32,
        file_id: u64,
        _ext: [u8; 8], // FILE_ID_128 剩余空间（FileIdDescriptor 类型不使用）
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenFileById(
            volumehint: HANDLE,
            lpfileid: *const c_void,
            dwdesiredaccess: DWORD,
            dwsharemode: DWORD,
            lpsecurityattributes: *mut c_void,
            dwflags: DWORD,
        ) -> HANDLE;
        fn GetFinalPathNameByHandleW(
            hfile: HANDLE,
            lpszfilepath: *mut u16,
            cchfilepath: DWORD,
            dwflags: DWORD,
        ) -> DWORD;
    }
    const FILE_ID_TYPE_FILE_ID_DESCRIPTOR: u32 = 2;
    const FILE_SHARE_ALL: DWORD = 1 | 2 | 4;
    const FILE_FLAG_BACKUP_SEMANTICS: DWORD = 0x0200_0000;
    const VOLUME_NAME_DOS: DWORD = 0x1;
    const FILE_READ_ATTRIBUTES: DWORD = 0x0080;

    // 提示句柄用 access=0（GENERIC_READ 需提权，非提权 shell err=5；access=0 实测可开）
    let h = open_volume_ro(root).ok()?;
    let mk = |id: u64| FileIdDescriptor {
        dw_size: 24,
        ty: FILE_ID_TYPE_FILE_ID_DESCRIPTOR,
        file_id: id,
        _ext: [0; 8],
    };
    // 原样 64 位优先（USN 记录的 FileReferenceNumber 即 FileId），失败退 mask 48 位
    let mut hf = unsafe {
        OpenFileById(h, &mk(frn) as *const _ as *const c_void, FILE_READ_ATTRIBUTES, FILE_SHARE_ALL, std::ptr::null_mut(), FILE_FLAG_BACKUP_SEMANTICS)
    };
    if hf == INVALID_HANDLE_VALUE {
        hf = unsafe {
            OpenFileById(h, &mk(frn & 0x0000_FFFF_FFFF_FFFF) as *const _ as *const c_void, FILE_READ_ATTRIBUTES, FILE_SHARE_ALL, std::ptr::null_mut(), FILE_FLAG_BACKUP_SEMANTICS)
        };
    }
    close_handle_raw(h);
    if hf == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut buf = [0u16; 1024];
    let n = unsafe { GetFinalPathNameByHandleW(hf, buf.as_mut_ptr(), 1024, VOLUME_NAME_DOS) };
    unsafe { CloseHandle(hf) };
    if n == 0 || n as usize > buf.len() {
        return None;
    }
    // 返回 \\?\D:\... → 去前缀
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    Some(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

fn close_handle_raw(h: HANDLE) {
    unsafe { CloseHandle(h) };
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn open_volume(root: &str) -> Result<HANDLE, DWORD> {
    open_volume_with(root, FILE_GENERIC_READ.0)
}

/// 零特权打开（USN 查询/读取不需要管理员，MSDN：access=0 即可）
pub fn open_volume_ro(root: &str) -> Result<HANDLE, DWORD> {
    open_volume_with(root, 0)
}

fn open_volume_with(root: &str, access: DWORD) -> Result<HANDLE, DWORD> {
    // 规范化：接受 "D" / "D:" / "D:\" ——调用方（前端命令）可能已剥掉冒号
    let vol = root.trim().trim_end_matches(['\\', ':']);
    if vol.is_empty() || vol.len() != 1 {
        return Err(2); // ERROR_FILE_NOT_FOUND：非法卷根
    }
    let path = to_wide(&format!("\\\\.\\{}:", vol));
    let h = unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            access,
            FILE_SHARE_MODE(FILE_SHARE_READ | FILE_SHARE_WRITE),
            None,
            FILE_CREATION_DISPOSITION(OPEN_EXISTING),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    };
    match h {
        Ok(h) => Ok(h),
        Err(_) => Err(last_win32_error()),
    }
}

pub struct JournalState {
    pub journal_id: u64,
    pub next_usn: u64,
}

/// 启用 SeManageVolumePrivilege（执行卷维护任务）——QUERY/ENUM/CREATE 系 FSCTL 要求该特权
/// 处于「已启用」状态（令牌默认「持有但禁用」；fsutil 启动时会启用全部特权，故对照永远成功）
pub fn enable_manage_volume_privilege() -> Result<(), DWORD> {
    const SE_PRIVILEGE_ENABLED: u32 = 0x0000_0002;
    const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
    const TOKEN_QUERY: u32 = 0x0008;
    const ERROR_NOT_ALL_ASSIGNED: u32 = 1300;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct Luid {
        LowPart: u32,
        HighPart: i32,
    }
    #[repr(C)]
    #[allow(non_snake_case)]
    struct TokPrivOneLuid {
        PrivilegeCount: u32,
        Luid: Luid,
        Attributes: u32,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(proc_handle: isize, desired: u32, tok: *mut isize) -> i32;
        fn LookupPrivilegeValueW(system: *const u16, name: *const u16, luid: *mut Luid) -> i32;
        fn AdjustTokenPrivileges(
            tok: isize,
            disable_all: i32,
            new_state: *const TokPrivOneLuid,
            buf_len: u32,
            prev: *mut core::ffi::c_void,
            ret_len: *mut u32,
        ) -> i32;
        fn SetLastError(code: u32);
    }

    unsafe {
        let mut tok: isize = 0;
        if OpenProcessToken(-1isize, TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut tok) == 0 {
            return Err(GetLastError());
        }
        let name = to_wide("SeManageVolumePrivilege");
        let mut luid = Luid { LowPart: 0, HighPart: 0 };
        if LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut luid) == 0 {
            let e = GetLastError();
            CloseHandle(HANDLE(tok as *mut core::ffi::c_void));
            return Err(e);
        }
        let tp = TokPrivOneLuid { PrivilegeCount: 1, Luid: luid, Attributes: SE_PRIVILEGE_ENABLED };
        let mut prev = [0u8; 64];
        let mut ret_len: u32 = 0;
        SetLastError(0); // 清残留——AdjustTokenPrivileges 成功时可能留下旧值 1300 造成误报
        if AdjustTokenPrivileges(tok, 0, &tp, 64, prev.as_mut_ptr() as *mut core::ffi::c_void, &mut ret_len) == 0 {
            let e = GetLastError();
            CloseHandle(HANDLE(tok as *mut core::ffi::c_void));
            return Err(e);
        }
        let e = GetLastError();
        CloseHandle(HANDLE(tok as *mut core::ffi::c_void));
        if e == ERROR_NOT_ALL_ASSIGNED {
            // 令牌根本不含该特权（非管理员）——保持原错误码语义
            return Err(ERROR_NOT_ALL_ASSIGNED);
        }
        Ok(())
    }
}

/// QUERY journal：返回 (journal_id, next_usn)；err=1 表示 journal 不存在
///
/// USN 门禁（实测 2026-12）：QUERY 在多数非 fsutil 进程被系统拦为 err=1，
/// 而 READ(46) 完全开放、fsutil usn queryjournal 有映像级豁免——故 QUERY 失败时
/// 自动降级为 fsutil 解析（非管理员可用），保证增量监听链路始终可用。
pub fn query_journal(h: HANDLE, root: &str) -> Result<JournalState, DWORD> {
    let mut returned: DWORD = 0;
    let mut out = [0u8; 64];
    let ok = unsafe {
        DeviceIoControl(
            h,
            FSCTL_QUERY_USN_JOURNAL,
            None,
            0,
            Some(out.as_mut_ptr() as *mut c_void),
            64,
            Some(&mut returned),
            None,
        )
    };
    if ok.is_err() {
        let e = last_win32_error();
        if e == 1 {
            // USN 门禁：QUERY 被拦 → fsutil 兜底（见上）
            if let Some(s) = query_journal_via_fsutil(root) {
                return Ok(s);
            }
        }
        return Err(e);
    }
    Ok(JournalState {
        journal_id: u64::from_le_bytes(out[..8].try_into().unwrap()),
        // USN_JOURNAL_DATA_V0 布局：UsnJournalID@0, FirstUsn@8, NextUsn@16（此前误读 FirstUsn 为游标，
        // 导致 ENUM 的 HighUsn < 实际游标，内核拒 err=1——2026-12-30 排查确认）
        next_usn: u64::from_le_bytes(out[16..24].try_into().unwrap()),
    })
}

/// fsutil 兜底：`fsutil usn queryjournal <vol>` 有映像级豁免（实测），解析其输出前两个
/// 16 进制数（Usn Journal ID、Next Usn——字段顺序在各版本稳定）。返回 None 表示解析失败。
fn query_journal_via_fsutil(root: &str) -> Option<JournalState> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    let vol = root.trim_end_matches('\\').trim_end_matches(':');
    let out = Command::new("fsutil")
        .args(["usn", "queryjournal", &format!("{vol}:")])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()?;
    // 系统中文系统输出 GBK；英文/UTF-8 输出 ASCII——两种解码都试，hex 部分不受影响
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let text = if out.stdout.iter().any(|&b| b == 0) || text.contains('\u{fffd}') {
        decode_gbk(&out.stdout).unwrap_or(text)
    } else {
        text
    };
    // 抓所有 0x 开头的 64 位 hex，前两个依次为 Journal ID、Next Usn
    let mut vals = [0u64; 2];
    let mut n = 0;
    for tok in text.split(|c: char| c == ':' || c == '\n' || c == '\r') {
        let t = tok.trim();
        if let Some(hex) = t.strip_prefix("0x") {
            let hex: String = hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            if hex.len() >= 8 {
                if let Ok(v) = u64::from_str_radix(&hex, 16) {
                    vals[n] = v;
                    n += 1;
                    if n == 2 {
                        break;
                    }
                }
            }
        }
    }
    if n == 2 {
        Some(JournalState { journal_id: vals[0], next_usn: vals[1] })
    } else {
        None
    }
}

/// GBK → UTF-16 解码（Windows 多字节码页 936，仅处理 fsutil 输出这种短文本）
fn decode_gbk(bytes: &[u8]) -> Option<String> {
    const CP_GBK: u32 = 936;
    #[link(name = "kernel32")]
    extern "system" {
        fn MultiByteToWideChar(
            codepage: u32, flags: u32, src: *const u8, src_len: i32, dst: *mut u16, dst_len: i32,
        ) -> i32;
    }
    unsafe {
        let need = MultiByteToWideChar(CP_GBK, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        if need <= 0 {
            return None;
        }
        let mut w = vec![0u16; need as usize];
        let got = MultiByteToWideChar(CP_GBK, 0, bytes.as_ptr(), bytes.len() as i32, w.as_mut_ptr(), need);
        if got <= 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&w[..got as usize]))
    }
}

/// USN 环境自诊断（FR-16）：按 FSCTL 逐个探测，分类环境判定。
/// 门禁指纹（2026-12 实证）：良性 FSCTL（10/25）报非 1 错误而 USN 系（36/44）报 err=1
/// = 系统「USN 门禁」定向拦截；此时增量监听仍可用（fsutil queryjournal 豁免 + READ 直调）。
pub struct UsnProbe {
    pub name: &'static str,
    pub ok: bool,
    pub last_error: u32,
}

pub struct UsnDiagnosis {
    pub probes: Vec<UsnProbe>,
    pub read_open: bool,
    pub read_error: u32,
    pub fsutil_ok: bool,
    pub verdict: &'static str, // ok / gated / unavailable
}

pub fn diagnose_usn(root: &str) -> UsnDiagnosis {
    // 按生产调用序列单趟探测（2026-12-30 实验结论）：
    // - 旧畸形探针（空参 10/25）本身会触发拦截（E15），已移除；
    // - ENUM 必须与 QUERY 同句柄（E16/E17：重开句柄后 ENUM 被拦；E18：同句柄 QUERY→ENUM 通过），
    //   与生产 build_inventory 的序列一致。
    let mut probes: Vec<UsnProbe> = Vec::new();

    // 1+2) QUERY 与 ENUM：同句柄先后发（生产 build_inventory 的真实序列）
    let (mut query_ok, mut query_err, mut js) = (false, 0u32, None);
    let (mut enum_ok, mut enum_err) = (false, 0u32);
    if let Ok(h) = open_volume(root).or_else(|_| open_volume_ro(root)) {
        match query_journal(h, root) {
            Ok(state) => {
                query_ok = true;
                // ENUM 紧随 QUERY，同一句柄（E18 通过序列）
                match enum_mft(h, state.next_usn, &mut |_frn, _parent, _name, _is_dir| {}) {
                    Ok(()) => enum_ok = true,
                    Err(e) => enum_err = e,
                }
                js = Some(state);
            }
            Err(e) => query_err = e,
        }
        close_handle(h);
    }
    probes.push(UsnProbe { name: "QUERY(36) 生产通道", ok: query_ok, last_error: query_err });
    probes.push(UsnProbe { name: "ENUM(44) 全量建库", ok: enum_ok, last_error: enum_err });

    // 3) READ：生产 read_changes 非阻塞探测（bytes_to_wait=0）
    let mut read_open = false;
    let mut read_error = 0u32;
    if let Some(state) = &js {
        if let Ok(h) = open_volume(root).or_else(|_| open_volume_ro(root)) {
            match read_changes(h, state, 1) {
                Ok(_) => read_open = true,
                Err(e) => read_error = e,
            }
            close_handle(h);
        }
    }
    probes.push(UsnProbe { name: "READ(46) 直调", ok: read_open, last_error: read_error });

    let query = &probes[0];
    let _ = query; // probes[0] 供上层展示；verdict 以生产链路实测为准
    // READ 打开 = 增量监听生产链路完整可用；只有 QUERY 信息（fsutil 兜底）= 降级可用
    let fsutil_ok = !query_ok && js.is_some();
    let verdict = if read_open {
        "ok"
    } else if fsutil_ok {
        "gated"
    } else {
        "unavailable"
    };
    UsnDiagnosis { probes, read_open, read_error, fsutil_ok, verdict }
}
pub fn enum_mft(h: HANDLE, high_usn: u64, visit: &mut dyn FnMut(u64, u64, &[u16], bool)) -> Result<(), DWORD> {
    // MFT_ENUM_DATA_V0 正确布局（MSDN）：{StartFileReferenceNumber:u64, LowUsn:u64, HighUsn:u64} 24 字节。
    // HighUsn 必须取 QUERY 返回的真实 next_usn（传 0 会被内核拒为 err=1，E18 实证）；
    // 此前误用 {start,major,minor} 16 字节布局——同样报 err=1，被误判为「USN 门禁拦截」。
    #[repr(C)]
    struct Med {
        start: u64,
        low_usn: u64,
        high_usn: u64,
    }
    let mut med = Med { start: 0, low_usn: 0, high_usn };
    let mut out = vec![0u8; 16 << 20];
    let mut returned: DWORD = 0;
    loop {
        let ok = unsafe {
            DeviceIoControl(
                h,
                FSCTL_ENUM_USN_DATA,
                Some(&mut med as *mut Med as *mut c_void),
                std::mem::size_of::<Med>() as DWORD,
                Some(out.as_mut_ptr() as *mut c_void),
                out.len() as DWORD,
                Some(&mut returned),
                None,
            )
        };
        if ok.is_err() {
            let e = last_win32_error();
            // ERROR_HANDLE_EOF(38) = 枚举正常完成（MSDN 语义；2026-12-30 实测 699,819 条后以此收尾）
            if e == 38 {
                return Ok(());
            }
            return Err(e);
        }
            if returned <= 8 {
                return Ok(());
            }
            let mut p = 8usize;
            while p + REC_HEADER <= returned as usize {
                let rec_len = u32::from_le_bytes(out[p..p + 4].try_into().unwrap()) as usize;
                if rec_len == 0 || rec_len < REC_HEADER {
                    break;
                }
                // FRN 保留完整 64 位（高位是 4 位序号 + 48 位 MFT 记录号）：
                // parent 同样带序号高位，两边必须同域才能父链相连（mask 低位曾致 99.9% 行父链断裂）
                let frn = u64::from_le_bytes(out[p + 8..p + 16].try_into().unwrap());
                let parent = u64::from_le_bytes(out[p + 16..p + 24].try_into().unwrap());
                let attrs = u32::from_le_bytes(out[p + 52..p + 56].try_into().unwrap());
                let name_bytes = u16::from_le_bytes(out[p + 56..p + 58].try_into().unwrap()) as usize;
                let name_off = u16::from_le_bytes(out[p + 58..p + 60].try_into().unwrap()) as usize;
                let end = p + name_off + name_bytes;
                if name_bytes > 0 && end <= returned as usize {
                    let chars = &out[p + name_off..end];
                    let wide: Vec<u16> = chars
                        .chunks_exact(2)
                        .map(|c| u16::from_le_bytes(c.try_into().unwrap()))
                        .collect();
                    visit(frn, parent, &wide, attrs & ATTR_DIR != 0);
                }
                p += rec_len;
            }
            med.start = u64::from_le_bytes(out[..8].try_into().unwrap());
    }
}

/// 一条 USN 变更（语义已归并：创建/删除/改名/内容变更）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Created { frn: u64, parent: u64, name: String, is_dir: bool },
    Deleted { frn: u64, parent: u64, name: String, is_dir: bool },
    Renamed { frn: u64, parent: u64, old: String, new: String, is_dir: bool },
    Modified { frn: u64, parent: u64, name: String, is_dir: bool },
    JournalWrap, // 日志溢出/游标失效信号（上层触发全量重建）
}

/// read_changes 的批内原始记录（归并前的中间形态）
struct PendingRec {
    frn: u64,
    parent: u64,
    name: String,
    is_dir: bool,
    rename_new: bool,
    rename_old: bool,
    create: bool,
    delete: bool,
    data: bool,
}

/// 读取一批变更直到游标追平（bytes_to_wait=0 非阻塞轮询模式）
/// 返回 (本批变更, 新游标)
pub fn read_changes(h: HANDLE, js: &JournalState, max: usize) -> Result<(Vec<Change>, u64), DWORD> {
    // 正确布局（8 字节自然对齐，56 字节；与 read-verify 实测成功的 --rdbypass 同款）：
    // {StartUsn:u64, ReasonMask:u32, ReturnBytesOnReturn:u32, BytesToWaitFor:u64, Timeout:u64, JournalId:u64}
    #[repr(C)]
    struct Rud {
        start_usn: u64,
        reason_mask: u32,
        bytes_on_return: u32,
        bytes_to_wait: u64,
        timeout: u64,
        journal_id: u64,
    }
    let mut rud = Rud {
        start_usn: js.next_usn,
        reason_mask: 0xFFFF_FFFF, // 全部 reason（0 = 不报任何变更——实测踩坑）
        bytes_on_return: 0,
        bytes_to_wait: 0, // 非阻塞轮询
        timeout: 0,
        journal_id: js.journal_id,
    };
    let mut out = vec![0u8; 1 << 20];
    let mut returned: DWORD = 0;
    let ok = unsafe {
        DeviceIoControl(
            h,
            FSCTL_READ_USN_JOURNAL,
            Some(&mut rud as *mut Rud as *mut c_void),
            std::mem::size_of::<Rud>() as DWORD,
            Some(out.as_mut_ptr() as *mut c_void),
            out.len() as DWORD,
            Some(&mut returned),
            None,
        )
    };
    if ok.is_err() {
        return Err(last_win32_error());
    }
    let next_usn = u64::from_le_bytes(out[..8].try_into().unwrap());
    let mut changes = Vec::new();
    let mut pending: Vec<PendingRec> = Vec::new();
    let mut p = 8usize;
    while p + REC_HEADER <= returned as usize && changes.len() < max {
        let rec_len = u32::from_le_bytes(out[p..p + 4].try_into().unwrap()) as usize;
        if rec_len == 0 || rec_len < REC_HEADER {
            break;
        }
        let reason = u32::from_le_bytes(out[p + 40..p + 44].try_into().unwrap());
        // FRN 保留完整 64 位（与 parent 同域；见 enum_mft 同注释）
        let frn = u64::from_le_bytes(out[p + 8..p + 16].try_into().unwrap());
        let parent = u64::from_le_bytes(out[p + 16..p + 24].try_into().unwrap());
        let attrs = u32::from_le_bytes(out[p + 52..p + 56].try_into().unwrap());
        let is_dir = attrs & ATTR_DIR != 0;
        let name_bytes = u16::from_le_bytes(out[p + 56..p + 58].try_into().unwrap()) as usize;
        let name_off = u16::from_le_bytes(out[p + 58..p + 60].try_into().unwrap()) as usize;
        let mut name = String::new();
        let end = p + name_off + name_bytes;
        if name_bytes > 0 && end <= returned as usize {
            let wide: Vec<u16> = out[p + name_off..end]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes(c.try_into().unwrap()))
                .collect();
            name = String::from_utf16_lossy(&wide);
        }
        // 原始记录收集（不做单条归并）——跨记录配对在批尾统一处理：
        // RENAME_OLD/RENAME_NEW 按 FRN 配对成完整 Renamed；CREATE 与后续 DATA 合并为 Created
        // CLOSE 位是「写完成」标志，剥离后再分类
        let r = reason & !R_CLOSE;
        pending.push(PendingRec {
            frn,
            parent,
            name,
            is_dir,
            rename_new: r & R_RENAME_NEW != 0,
            rename_old: r & R_RENAME_OLD != 0,
            create: r & R_FILE_CREATE != 0,
            delete: r & R_FILE_DELETE != 0,
            data: r & (R_DATA_OVERWRITE | R_DATA_EXTEND | R_DATA_TRUNCATION) != 0,
        });
        p += rec_len;
    }

    // ---- 批内归并（顺序敏感：RENAME_OLD 先于 RENAME_NEW 出现）----
    let mut old_names: std::collections::HashMap<u64, (String, u64, bool)> =
        std::collections::HashMap::new();
    let mut created_data: std::collections::HashSet<u64> = std::collections::HashSet::new();
    for rec in &pending {
        if rec.rename_old {
            old_names.insert(rec.frn, (rec.name.clone(), rec.parent, rec.is_dir));
        }
    }
    for rec in &pending {
        let chg = if rec.rename_new {
            let old = old_names
                .remove(&rec.frn)
                .map(|(n, _, _)| n)
                .unwrap_or_default();
            Change::Renamed {
                frn: rec.frn,
                parent: rec.parent,
                old,
                new: rec.name.clone(),
                is_dir: rec.is_dir,
            }
        } else if rec.delete {
            Change::Deleted {
                frn: rec.frn,
                parent: rec.parent,
                name: rec.name.clone(),
                is_dir: rec.is_dir,
            }
        } else if rec.create {
            // 新建 + 同批数据写入 = 一次 Created（落库时数据已在）；记入 set 供后续 data 记录去重
            created_data.insert(rec.frn);
            Change::Created {
                frn: rec.frn,
                parent: rec.parent,
                name: rec.name.clone(),
                is_dir: rec.is_dir,
            }
        } else if rec.data {
            if created_data.contains(&rec.frn) {
                continue; // 同批已按 Created 归并（新建即写入的典型场景）
            }
            Change::Modified {
                frn: rec.frn,
                parent: rec.parent,
                name: rec.name.clone(),
                is_dir: rec.is_dir,
            }
        } else {
            continue; // 其余 reason（属性变更等）忽略
        };
        changes.push(chg);
    }
    Ok((changes, next_usn))
}

pub fn close_handle(h: HANDLE) {
    unsafe {
        CloseHandle(h);
    }
}

// ---------- 全量建库：ENUM 优先，被 USN 门禁拦时降级为目录遍历 ----------

/// 一个文件/目录的建库行（遍历产物流式回调）
pub struct WalkRow {
    pub frn: u64,
    pub parent_frn: u64,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,  // 遍历路线直接可得；MFT 路线无（标准 USN 记录不带 size）
    pub mtime: u64, // Unix 秒；MFT 路线填 0（后续由增量/懒加载补）
}

/// 全量建库入口（带自动降级）：
/// 1) ENUM_USN_DATA（最快，千万级 30s~2min；需管理员且未被门禁拦）
/// 2) 失败 → 目录遍历（FindFirstFileEx 递归；FRN 由 OpenFileById 补齐——遍历无法直接拿 FRN 时用 0 占位）
/// 返回 (路径, 行数)。回调逐行产出，上层负责写 store + 内存索引。
///
/// 注：目录遍历路线拿不到真实 FRN（NTFS FRN 只能经 ENUM 或 OpenFileById 获取），
/// 此时 frn 用递增合成 ID（高位打 0x8000_0000_0000_0000 标记），parent 由遍历结构维护。
pub fn build_inventory(
    root: &str,
    excludes: &[String],
    mut on_row: impl FnMut(WalkRow),
    on_progress: &mut dyn FnMut(usize, String),
) -> Result<(String, usize), String> {
    // 路线 1：ENUM（HighUsn 取 QUERY 的 next_usn）。
    // 句柄选择：ENUM 需要带读权限的卷句柄（管理员提权 open_volume）；
    // access=0 句柄可 QUERY 但 ENUM 报 err=1（2026-12-30 E29 实测），故不回退 ro 句柄。
    let h = open_volume(root);
    if let Ok(h) = h {
        let high_usn = query_journal(h, root).map(|s| s.next_usn).unwrap_or(0);
        let mut n = 0usize;
        let r = enum_mft(h, high_usn, &mut |frn, parent, name, is_dir| {
            let s: String = String::from_utf16_lossy(name);
            // ENUM 路线无完整路径（父链在建库后才可重建），按名称规则过滤；
            // 路径规则由上层回调判（重建后一次性剔除代价大，可接受）
            on_row(WalkRow { frn, parent_frn: parent, name: s, is_dir, size: 0, mtime: 0 });
            n += 1;
            if n % 200_000 == 0 {
                on_progress(n, format!("MFT 枚举 {n} 项"));
            }
        });
        close_handle(h);
        if r.is_ok() {
            return Ok(("mft".into(), n));
        }
    }
    // 路线 2：目录遍历降级
    on_progress(0, "ENUM 被拦（USN 门禁），降级目录遍历".into());
    let n = walk_tree(root, excludes, &mut on_row, on_progress)?;
    Ok(("walk".into(), n))
}

/// 名称/路径规则匹配（与 app-tauri::path_excluded 同语义；monitor 侧独立实现避免反向依赖）
fn rule_match(rule: &str, path: &str, name: &str) -> bool {
    let r = rule.trim();
    if r.is_empty() {
        return false;
    }
    if r.contains(':') || r.contains('\\') {
        // 路径规则：前缀（整树排除）
        let rn = r.trim_end_matches(['\\', '/']);
        path.eq_ignore_ascii_case(rn) || path.to_lowercase().starts_with(&format!("{}\\", rn.to_lowercase()))
    } else if let Some(prefix) = r.strip_prefix('*') {
        name.to_lowercase().ends_with(&prefix.to_lowercase())
    } else if let Some(suffix) = r.strip_suffix('*') {
        name.to_lowercase().starts_with(&suffix.to_lowercase())
    } else {
        name.eq_ignore_ascii_case(r)
    }
}

const SYNTH_MASK: u64 = 0x8000_0000_0000_0000;

fn walk_tree(
    root: &str,
    excludes: &[String],
    on_row: &mut dyn FnMut(WalkRow),
    on_progress: &mut dyn FnMut(usize, String),
) -> Result<usize, String> {
    use std::sync::atomic::{AtomicU64, Ordering as AO};

    #[link(name = "kernel32")]
    extern "system" {
        fn FindFirstFileExW(
            pattern: *const u16, level: i32, data: *mut c_void, cls: i32, srch: *mut c_void, flags: u32,
        ) -> HANDLE;
        fn FindNextFileW(h: HANDLE, data: *mut c_void) -> i32;
        fn FindClose(h: HANDLE) -> i32;
    }
    const FIND_FIRST_EX_LARGE_FETCH: u32 = 2;
    // WIN32_FIND_DATAW 标准布局（MSDN；wfd_dump2.exe 对 131072 字节文件双 flags 实测一致，2026-12-30）：
    // attrs@0, ctime@4, atime@12, wtime@20..28, sizeHigh@28..32, sizeLow@32..36,
    // reserved@36..44, name@44（260 个 u16），altName@564
    // 此前两版错误：sizeLow 误读 @28（wtime 残片→EB/TB 级巨数入库）；name 误读 @48（丢前 2 字符）
    const WFD_LEN: usize = 596;

    let counter = AtomicU64::new(1); // 合成 FRN 计数
    let total = std::sync::atomic::AtomicUsize::new(0);
    let root_path = root.trim_end_matches(['\\', ':']).to_string() + ":";

    struct DirJob {
        dir_path: String,       // 完整路径（用于拼子项 pattern）
        synth_frn: u64,         // 该目录的合成 FRN
    }
    // 手工栈替代递归（深度上限＝磁盘深度，防栈溢出）
    let mut stack: Vec<DirJob> = vec![DirJob { dir_path: root_path.clone(), synth_frn: 0 }];

    while let Some(job) = stack.pop() {
        let pattern_wide: Vec<u16> = format!("{}\\*", job.dir_path)
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut wfd = vec![0u8; WFD_LEN];
        let h = unsafe {
            FindFirstFileExW(
                pattern_wide.as_ptr(), 0, wfd.as_mut_ptr() as *mut c_void, 0,
                std::ptr::null_mut(), FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        if h == INVALID_HANDLE_VALUE {
            continue; // 无权限/不可访问目录跳过
        }
        loop {
            let attrs = u32::from_le_bytes(wfd[0..4].try_into().unwrap());
            let size_high = u32::from_le_bytes(wfd[28..32].try_into().unwrap()) as u64;
            let size_low = u32::from_le_bytes(wfd[32..36].try_into().unwrap()) as u64;
            let size = size_low | (size_high << 32);
            // wtime@20..28（FILETIME，标准位）
            let ft = u64::from_le_bytes(wfd[20..28].try_into().unwrap());
            let mtime = if ft >= 116_444_736_000_000_000 { (ft - 116_444_736_000_000_000) / 10_000_000 } else { 0 };
            let name_raw: Vec<u16> = {
                let mut v = Vec::with_capacity(260);
                for i in 0..260usize {
                    let c = u16::from_le_bytes(wfd[44 + i * 2..46 + i * 2].try_into().unwrap());
                    if c == 0 {
                        break;
                    }
                    v.push(c);
                }
                v
            };
            let name = String::from_utf16_lossy(&name_raw);
            let is_dir = attrs & 0x10 != 0;
            let skip_special = name == "." || name == "..";
            // FR-16 剪枝：名称规则（*.tmp 等）直接跳过；目录再判「路径规则」——
            // 命中则整个子树不入栈（子项与后代全部不遍历、不入索引）
            let child_path = format!("{}\\{}", job.dir_path, name);
            if !skip_special && !excludes.iter().any(|r| rule_match(r, &child_path, &name)) {
                let frn = counter.fetch_add(1, AO::Relaxed) | SYNTH_MASK;
                on_row(WalkRow {
                    frn,
                    parent_frn: job.synth_frn,
                    name: name.clone(),
                    is_dir,
                    size: if is_dir { 0 } else { size },
                    mtime,
                });
                let n = total.fetch_add(1, AO::Relaxed) + 1;
                if n % 50_000 == 0 {
                    on_progress(n, format!("遍历 {n} 项 · 当前 {}", job.dir_path));
                }
                if is_dir {
                    stack.push(DirJob {
                        dir_path: child_path,
                        synth_frn: frn,
                    });
                }
            }
            if unsafe { FindNextFileW(h, wfd.as_mut_ptr() as *mut c_void) } == 0 {
                break;
            }
        }
        unsafe { FindClose(h) };
    }
    Ok(total.into_inner())
}
