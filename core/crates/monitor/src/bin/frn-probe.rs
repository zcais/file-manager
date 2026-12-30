// NT 层 FRN→路径：NtCreateFile + FILE_OPEN_BY_FILE_ID（ObjectAttributes.ObjectName = "\??\D:" + FileId 编码）
// 打开后 GetFinalPathNameByHandleW 取 DOS 路径
use std::fs;
use std::os::windows::io::AsRawHandle;

fn real_frn(p: &std::path::Path) -> Option<u64> {
    #[repr(C)]
    struct Bh {
        serial: u32,
        links: u32,
        high: u32,
        low: u32,
    }
    extern "system" {
        fn GetFileInformationByHandle(h: *mut core::ffi::c_void, info: *mut Bh) -> i32;
    }
    let f = fs::File::open(p).ok()?;
    let mut b = Bh { serial: 0, links: 0, high: 0, low: 0 };
    let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle() as _, &mut b) };
    if ok == 0 {
        return None;
    }
    Some(((b.high as u64) << 32) | b.low as u64)
}

type H = *mut core::ffi::c_void;

#[repr(C)]
struct UniStr {
    len: u16,
    max: u16,
    buf: *mut u16,
}

#[repr(C)]
struct ObjAttr {
    len: u32,
    root: H,
    name: *const UniStr,
    attrs: u32,
    sec_desc: *mut core::ffi::c_void,
    sec_qos: *mut core::ffi::c_void,
}

#[repr(C)]
struct IoStatus {
    status: i32,
    _pad: u32,
    info: usize,
}

fn nt_open_by_id(root_handle: H, frn: u64) -> Result<H, i32> {
    extern "system" {
        fn NtCreateFile(
            handle: *mut H,
            access: u32,
            obj: *mut ObjAttr,
            iosb: *mut IoStatus,
            alloc: *mut core::ffi::c_void,
            attrs: u32,
            share: u32,
            disp: u32,
            opts: u32,
            eb: *mut core::ffi::c_void,
            eblen: u32,
        ) -> i32;
        fn CloseHandle(h: H) -> i32;
    }
    const FILE_OPEN_BY_FILE_ID: u32 = 0x0000_0020;
    const FILE_OPEN: u32 = 0x0000_0001;
    // ObjectName = FileId 原始 8 字节（相对 RootDirectory=卷/目录句柄；UNICODE_STRING 长度按字节）
    let id_bytes = frn.to_le_bytes();
    let mut raw: Vec<u8> = id_bytes.to_vec();
    let mut us = UniStr { len: raw.len() as u16, max: raw.len() as u16, buf: raw.as_mut_ptr() as *mut u16 };
    let mut obj = ObjAttr { len: std::mem::size_of::<ObjAttr>() as u32, root: root_handle, name: &us as *const _ as *mut _, attrs: 0x0040, sec_desc: std::ptr::null_mut(), sec_qos: std::ptr::null_mut() };
    let mut iosb = IoStatus { status: 0, _pad: 0, info: 0 };
    let mut h: H = std::ptr::null_mut();
    let st = unsafe {
        NtCreateFile(
            &mut h,
            0x0080 | 0x0020, // FILE_READ_ATTRIBUTES | FILE_TRAVERSE（按 ID 打开要求 traverse 权）
            &mut obj,
            &mut iosb,
            std::ptr::null_mut(),
            0,
            7,
            FILE_OPEN,
            FILE_OPEN_BY_FILE_ID,
            std::ptr::null_mut(),
            0,
        )
    };
    let _ = unsafe { CloseHandle(root_handle) };
    if st < 0 {
        return Err(st);
    }
    Ok(h)
}

fn final_path(h: H) -> Option<String> {
    extern "system" {
        fn GetFinalPathNameByHandleW(h: H, buf: *mut u16, len: u32, flags: u32) -> u32;
        fn CloseHandle(h: H) -> i32;
    }
    let mut buf = [0u16; 1024];
    let n = unsafe { GetFinalPathNameByHandleW(h, buf.as_mut_ptr(), 1024, 0x1) };
    unsafe { CloseHandle(h) };
    if n == 0 || n as usize > buf.len() {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    Some(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

fn main() {
    let dir = std::path::PathBuf::from(r"D:\文件管理系统\temp_files");
    let f = dir.join("frn-probe.txt");
    fs::write(&f, "probe").unwrap();
    let frn = real_frn(&f).expect("get frn");
    println!("文件：{}", f.display());
    println!("真实 FRN：0x{frn:016X}");

    // hint = 目录句柄（access=0 可开）
    let dir_w: Vec<u16> = r"D:\文件管理系统\temp_files".encode_utf16().chain(Some(0)).collect();
    let vol_w: Vec<u16> = r"D:".encode_utf16().chain(Some(0)).collect();
    extern "system" {
        fn CreateFileW(a: *const u16, b: u32, c: u32, d: *mut core::ffi::c_void, e: u32, f: u32, g: H) -> H;
        fn GetLastError() -> u32;
    }
    let hd = unsafe { CreateFileW(dir_w.as_ptr(), 0, 7, std::ptr::null_mut(), 3, 0x0200_0000, std::ptr::null_mut()) };
    let hv = unsafe { CreateFileW(vol_w.as_ptr(), 0, 7, std::ptr::null_mut(), 3, 0x0200_0000, std::ptr::null_mut()) };
    println!("dir hint: bad={} err={}", (hd as isize) == -1, unsafe { GetLastError() });
    println!("vol hint: bad={} err={}", (hv as isize) == -1, unsafe { GetLastError() });

    for (label, use_vol, id) in [
        ("root=dir full64", false, frn),
        ("root=dir 48bit", false, frn & 0x0000_FFFF_FFFF_FFFF),
        ("root=vol full64", true, frn),
        ("root=vol 48bit", true, frn & 0x0000_FFFF_FFFF_FFFF),
    ] {
        let w = if use_vol { &vol_w } else { &dir_w };
        let rh = unsafe { CreateFileW(w.as_ptr(), 0, 7, std::ptr::null_mut(), 3, 0x0200_0000, std::ptr::null_mut()) };
        match nt_open_by_id(rh, id) {
            Ok(h) => match final_path(h) {
                Some(p) => println!("{label} → {p}"),
                None => println!("{label} → 句柄开了但取路径失败"),
            },
            Err(st) => println!("{label} → NtCreateFile status=0x{:08X}", st as u32),
        }
    }
}
