// WFD 全字段 hex dump（对 131072 字节的 wfd_calib.exe 自身）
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

fn main() {
    let pat: Vec<u16> = "D:\\文件管理系统\\temp_script\\wfd_calib.exe"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut wfd = vec![0u8; 640];
    let h = unsafe {
        FindFirstFileExW(pat.as_ptr(), 0, wfd.as_mut_ptr() as *mut core::ffi::c_void, 0, std::ptr::null_mut(), 2)
    };
    if h as isize == -1 {
        println!("FindFirst failed err={}", std::io::Error::last_os_error());
        return;
    }
    println!("real size = 131072 = 0x20000 (expect low=0x20000 high=0)");
    for row in 0..10usize {
        let line: Vec<String> = (0..16usize)
            .map(|i| format!("{:02x}", wfd[row * 16 + i]))
            .collect();
        println!("{:3}: {}", row * 16, line.join(" "));
    }
    unsafe { FindClose(h) };
}
