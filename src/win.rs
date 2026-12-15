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
    pub fn GetDeviceGammaRamp(dc: HANDLE, ramp: *mut c_void) -> i32;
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

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWinEventHook(min: u32, max: u32, module: HANDLE, proc_: unsafe extern "system" fn(HANDLE, u32, HANDLE, i32, i32, u32, u32), pid: u32, tid: u32, flags: u32) -> HANDLE;
    fn GetMessageW(msg: *mut [usize; 6], hwnd: HANDLE, min: u32, max: u32) -> i32;
    fn DispatchMessageW(msg: *const [usize; 6]) -> isize;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDisplayConfigBufferSizes(flags: u32, paths: *mut u32, modes: *mut u32) -> i32;
    fn QueryDisplayConfig(flags: u32, paths: *mut u32, path_buf: *mut [u32; 18], modes: *mut u32, mode_buf: *mut [u64; 8], topology: *mut c_void) -> i32;
    fn DisplayConfigGetDeviceInfo(header: *mut u32) -> i32;
}

static HDR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True if Windows HDR (advanced color) is on for any active display. Asks Windows each call; see `hdr_cached`.
pub fn hdr_on() -> bool {
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        // QDC_ONLY_ACTIVE_PATHS
        if GetDisplayConfigBufferSizes(2, &mut np, &mut nm) != 0 { return false; }
        let mut paths = vec![[0u32; 18]; np as usize];
        let mut modes = vec![[0u64; 8]; nm as usize];
        if QueryDisplayConfig(2, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), null_mut()) != 0 { return false; }
        paths.iter().take(np as usize).any(|p| {
            // DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO: header (type, size, adapter LUID, id), then a bit field. Target LUID and id sit at words 5..8 of the path.
            let mut q = [9u32, 32, p[5], p[6], p[7], 0, 0, 0];
            DisplayConfigGetDeviceInfo(q.as_mut_ptr()) == 0 && q[5] & 2 != 0
        })
    }
}

/// Re-reads HDR and remembers it. Call from display-change events, not per frame.
pub fn hdr_refresh() {
    HDR.store(hdr_on(), std::sync::atomic::Ordering::Relaxed);
}

pub fn hdr_cached() -> bool {
    HDR.load(std::sync::atomic::Ordering::Relaxed)
}

static ON_SCREEN: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

unsafe extern "system" fn screen_event(_: HANDLE, _: u32, _: HANDLE, _: i32, _: i32, _: u32, _: u32) {
    if let Some(f) = ON_SCREEN.get() { f() }
}

/// Calls `f` when the foreground window changes (alt-tab, a game starting or going fullscreen), the minimised window returns,
/// or the desktop switches (lock, unlock, UAC). The thread sleeps in GetMessage between events.
pub fn watch_screen(f: fn()) {
    if ON_SCREEN.set(f).is_err() { return; }
    std::thread::spawn(|| unsafe {
        // EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_DESKTOPSWITCH; out of context, skip own process
        for e in [0x3u32, 0x17, 0x20] { SetWinEventHook(e, e, null_mut(), screen_event, 0, 0, 0x2); }
        let mut msg = [0usize; 6];
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { DispatchMessageW(&msg); }
    });
}
