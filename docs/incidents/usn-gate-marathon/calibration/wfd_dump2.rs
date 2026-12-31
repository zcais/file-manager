// WFD 全字段 hex dump（可配路径参数）——终极校准：同一二进制同时跑两种 flags
use std::convert::TryInto;

#[link(name = "kernel32")]
extern "system" {
    fn FindFirstFileExW(
        pattern: *const u16,
        level: i32,
        data: *mut core::ffi::c_void,
        cls: i32,
        srch: *mut core::ffi::c_void,
        flags: u32,
    ) -> *mut core::ffi::c_void;
    fn FindClose(h: *mut core::ffi::c_void) -> i32;
}

fn dump(label: &str, pat: &[u16], flags: u32) {
    let mut wfd = vec![0u8; 640];
    let h = unsafe {
        FindFirstFileExW(pat.as_ptr(), 0, wfd.as_mut_ptr() as *mut core::ffi::c_void, 0, std::ptr::null_mut(), flags)
    };
    if h as isize == -1 {
        println!("{label}: FindFirst failed err={}", std::io::Error::last_os_error());
        return;
    }
    println!("--- {label} (flags={flags}) ---");
    for row in 0..4usize {
        let line: Vec<String> = (0..16usize).map(|i| format!("{:02x}", wfd[row * 16 + i])).collect();
        println!("{:3}: {}", row * 16, line.join(" "));
    }
    unsafe { FindClose(h) };
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // 默认校准目标：本体（131072 字节 = 0x20000）
    let path = args.get(1).cloned().unwrap_or_else(|| {
        std::env::current_exe().unwrap().to_string_lossy().to_string()
    });
    println!("real size = {}", std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0));
    let pat_std: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    dump("LARGE_FETCH", &pat_std, 2);
    dump("plain FindFirstFileEx", &pat_std, 0);
}
