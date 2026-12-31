// WFD 偏移校准：对 D:\mnt\equipment_ledger_table_structure.md (7,499?字节，实测对比) 打印 0..64 全 hex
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
    fn FindNextFileW(h: *mut core::ffi::c_void, data: *mut core::ffi::c_void) -> i32;
    fn FindClose(h: *mut core::ffi::c_void) -> i32;
}

fn main() {
    // 目标：equipment_ledger_table_structure.md（dir 输出显示 6,156 字节 = 0x1814）
    let pat: Vec<u16> = "D:\\mnt\\equipment_ledger_table_structure.md"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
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
    // 已知真实值：size=6156 (0x1814)
    let target = 6156u32;
    for off in 0..56usize {
        let v32 = u32::from_le_bytes(wfd[off..off + 4].try_into().unwrap());
        let tag = if v32 == target { "  <== size low?" } else { "" };
        if v32 != 0 || off < 44 {
            println!("off {:2}: {:10} (0x{:08x}){}", off, v32, v32, tag);
        }
    }
    unsafe { FindClose(h) };
}
