#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::ptr::null_mut;

pub type HANDLE = *mut c_void;

#[repr(C)]
pub struct DISPLAY_DEVICEW {
    pub cb: u32,
    pub DeviceName: [u16; 32],
    pub DeviceString: [u16; 128],
    pub StateFlags: u32,
    pub DeviceID: [u16; 128],
    pub DeviceKey: [u16; 128],
}

#[repr(C)]
struct SHELLEXECUTEINFOW {
    cbSize: u32,
    fMask: u32,
    hwnd: HANDLE,
    lpVerb: *const u16,
    lpFile: *const u16,
    lpParameters: *const u16,
    lpDirectory: *const u16,
    nShow: i32,
    hInstApp: HANDLE,
    lpIDList: *mut c_void,
    lpClass: *const u16,
    hkeyClass: HANDLE,
    dwHotKey: u32,
    hIcon: HANDLE,
    hProcess: HANDLE,
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn EnumDisplayDevicesW(device: *const u16, num: u32, dd: *mut DISPLAY_DEVICEW, flags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateDCW(driver: *const u16, device: *const u16, port: *const u16, mode: *const c_void) -> HANDLE;
    pub fn DeleteDC(dc: HANDLE) -> i32;
    pub fn SetDeviceGammaRamp(dc: HANDLE, ramp: *const c_void) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(key: isize, sub: *const u16, value: *const u16, flags: u32, ty: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    fn RegSetKeyValueW(key: isize, sub: *const u16, value: *const u16, ty: u32, data: *const c_void, size: u32) -> i32;
    fn RegDeleteKeyValueW(key: isize, sub: *const u16, value: *const u16) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteExW(info: *mut SHELLEXECUTEINFOW) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    fn GetExitCodeProcess(h: HANDLE, code: *mut u32) -> i32;
    fn CloseHandle(h: HANDLE) -> i32;
}

pub const HKLM: isize = 0x80000002u32 as i32 as isize;
pub const HKCU: isize = 0x80000001u32 as i32 as isize;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
}

pub fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) }
}

pub fn reg_dword(key: isize, sub: &str, value: &str) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    let r = unsafe { RegGetValueW(key, wide(sub).as_ptr(), wide(value).as_ptr(), 0x10, null_mut(), &mut data as *mut u32 as *mut c_void, &mut size) };
    (r == 0).then_some(data)
}

pub fn reg_string(key: isize, sub: &str, value: &str) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(key, wide(sub).as_ptr(), wide(value).as_ptr(), 0x2, null_mut(), buf.as_mut_ptr() as *mut c_void, &mut size) };
    (r == 0).then(|| from_wide(&buf))
}

pub fn set_reg_dword(key: isize, sub: &str, value: &str, data: u32) -> bool {
    unsafe { RegSetKeyValueW(key, wide(sub).as_ptr(), wide(value).as_ptr(), 4, &data as *const u32 as *const c_void, 4) == 0 }
}

pub fn set_reg_string(key: isize, sub: &str, value: &str, data: &str) -> bool {
    let d = wide(data);
    unsafe { RegSetKeyValueW(key, wide(sub).as_ptr(), wide(value).as_ptr(), 1, d.as_ptr() as *const c_void, (d.len() * 2) as u32) == 0 }
}

pub fn delete_reg_value(key: isize, sub: &str, value: &str) -> bool {
    unsafe { RegDeleteKeyValueW(key, wide(sub).as_ptr(), wide(value).as_ptr()) == 0 }
}

/// Runs this exe again as admin with `args` and waits. None if the UAC prompt was declined.
pub fn run_elevated(args: &str) -> Option<i32> {
    let exe = std::env::current_exe().ok()?;
    let (verb, file, params) = (wide("runas"), wide(&exe.to_string_lossy()), wide(args));
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = 0x40; // SEE_MASK_NOCLOSEPROCESS
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    unsafe {
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return None;
        }
        WaitForSingleObject(info.hProcess, u32::MAX);
        let mut code = 0u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Some(code as i32)
    }
}
