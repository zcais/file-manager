// minimal_usn.rs — isolation experiment: NO AdjustTokenPrivileges.
// QUERY(36) with 16B and 64B out; ENUM(44) with V0 16B-in and V1 28B-in.
use std::ffi::c_void;

type HANDLE = *mut c_void;
type DWORD = u32;
type BOOL = i32;
const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
const FILE_GENERIC_READ: DWORD = 0x0012_0089;
const FILE_SHARE_READ: DWORD = 1;
const FILE_SHARE_WRITE: DWORD = 2;
const OPEN_EXISTING: DWORD = 3;

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(name: *const u16, access: DWORD, share: DWORD, sa: *mut c_void, disp: DWORD, flags: DWORD, tpl: HANDLE) -> HANDLE;
    fn DeviceIoControl(h: HANDLE, code: DWORD, inp: *mut c_void, inlen: DWORD, outp: *mut c_void, outlen: DWORD, ret: *mut DWORD, ovl: *mut c_void) -> BOOL;
    fn CloseHandle(h: HANDLE) -> BOOL;
    fn GetLastError() -> DWORD;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn main() {
    let path = wide(r"\\.\D:");
    let h = unsafe {
        CreateFileW(path.as_ptr(), FILE_GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(), OPEN_EXISTING, 0, std::ptr::null_mut())
    };
    if h == INVALID_HANDLE_VALUE {
        println!("CreateFileW err={}", unsafe { GetLastError() });
        return;
    }
    println!("handle ok (FILE_GENERIC_READ, no privilege call)");

    let code36: DWORD = 0x0009_0090;
    let code44: DWORD = 0x0009_00B0;

    // QUERY with 16-byte out (exact USN_JOURNAL_DATA_V0)
    let mut out16 = [0u8; 16];
    let mut ret: DWORD = 0;
    let ok = unsafe { DeviceIoControl(h, code36, std::ptr::null_mut(), 0,
        out16.as_mut_ptr() as *mut c_void, 16, &mut ret, std::ptr::null_mut()) };
    println!("QUERY(36) out=16B: ok={} err={}", ok != 0, if ok != 0 { 0 } else { unsafe { GetLastError() } });

    // QUERY with 64-byte out
    let mut out64 = [0u8; 64];
    let ok = unsafe { DeviceIoControl(h, code36, std::ptr::null_mut(), 0,
        out64.as_mut_ptr() as *mut c_void, 64, &mut ret, std::ptr::null_mut()) };
    println!("QUERY(36) out=64B: ok={} err={}", ok != 0, if ok != 0 { 0 } else { unsafe { GetLastError() } });

    // ENUM with V0-style 16-byte in
    let mut out_big = vec![0u8; 1 << 20];
    let mut med0 = [0u8; 16];
    let ok = unsafe { DeviceIoControl(h, code44, med0.as_mut_ptr() as *mut c_void, 16,
        out_big.as_mut_ptr() as *mut c_void, out_big.len() as DWORD, &mut ret, std::ptr::null_mut()) };
    println!("ENUM(44) V0 16B-in: ok={} err={} ret={}", ok != 0, if ok != 0 { 0 } else { unsafe { GetLastError() } }, ret);

    // ENUM with V1-style 28-byte in (MinMajorVersion=2, MaxMajorVersion=2)
    let mut med1 = [0u8; 28];
    med1[16] = 2; med1[20] = 2;
    let ok = unsafe { DeviceIoControl(h, code44, med1.as_mut_ptr() as *mut c_void, 28,
        out_big.as_mut_ptr() as *mut c_void, out_big.len() as DWORD, &mut ret, std::ptr::null_mut()) };
    println!("ENUM(44) V1 28B-in: ok={} err={} ret={}", ok != 0, if ok != 0 { 0 } else { unsafe { GetLastError() } }, ret);

    unsafe { CloseHandle(h) };
}
