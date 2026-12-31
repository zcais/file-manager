// WFD 布局探针：打印 D:\mnt 第一个文件的全部关键字段 hex 与解析值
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
    let pat: Vec<u16> = "D:\\mnt\\*".encode_utf16().chain(std::iter::once(0)).collect();
    let mut wfd = vec![0u8; 592];
    let h = unsafe {
        FindFirstFileExW(
            pat.as_ptr(),
            0,
            wfd.as_mut_ptr() as *mut core::ffi::c_void,
            0,
            std::ptr::null_mut(),
            2,
        )
    };
    if h as isize == -1 {
        println!("FindFirst failed");
        return;
    }
    let mut shown = 0;
    loop {
        let attrs = u32::from_le_bytes(wfd[0..4].try_into().unwrap());
        let ctime = u64::from_le_bytes(wfd[4..12].try_into().unwrap());
        let atime = u64::from_le_bytes(wfd[12..20].try_into().unwrap());
        let wtime = u64::from_le_bytes(wfd[20..28].try_into().unwrap());
        let size = u64::from_le_bytes(wfd[28..36].try_into().unwrap());
        let mut name = String::new();
        for i in 0..260usize {
            let c = u16::from_le_bytes(wfd[44 + i * 2..46 + i * 2].try_into().unwrap());
            if c == 0 {
                break;
            }
            name.push(char::from_u32(c as u32).unwrap_or('?'));
        }
        if name != "." && name != ".." && attrs & 0x10 == 0 {
            println!(
                "name={} attrs={:#x}\n  ctime={:#x} atime={:#x} wtime={:#x}\n  size(bytes28..36)={} ({:#x})",
                name, attrs, ctime, atime, wtime, size, size
            );
            shown += 1;
            if shown >= 3 {
                break;
            }
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn FindNextFileW(h: *mut core::ffi::c_void, data: *mut core::ffi::c_void) -> i32;
        }
        if unsafe { FindNextFileW(h, wfd.as_mut_ptr() as *mut core::ffi::c_void) } == 0 {
            break;
        }
    }
    unsafe { FindClose(h) };
}
