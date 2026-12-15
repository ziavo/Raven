//! NVIDIA driver access through nvapi64.dll: Roblox profile settings (DRS) and digital vibrance.
//! Setting IDs come from Profile Inspector.

use crate::win::{from_wide, reg_string, wide, HKLM};
use std::ffi::c_void;

type P = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> P;
    fn GetProcAddress(m: P, name: *const u8) -> P;
}

const ENABLED_APIS: u32 = 0xB0CC0875;
const ENABLE: u32 = 0xB0D384C0;
const VK_PRESENT: u32 = 0x20D690F8;
const ULL_CPL: u32 = 0x0005F543; // control panel state: 0 off, 1 on, 2 ultra
const ULL_ENABLED: u32 = 0x10835000;
const PRERENDER: u32 = 0x007BA09E; // max pre-rendered frames, 0 = app decides
pub const OK: i32 = 0;
pub const APIS: u32 = 6; // DX11 + Vulkan; 7 (all, incl. DX12) crashes Roblox
const NO_PROFILE: i32 = -163;
const STR: usize = 4096;
const APP_SIZE: usize = 12296;
const SET_SIZE: usize = 12320;
const PROF_SIZE: usize = 4116;
const SET_ID: usize = 4100;
const SET_VALUE: usize = 8220;
const PROFILE: &str = "Roblox";

fn query(id: u32) -> Result<P, i32> {
    unsafe {
        let lib = LoadLibraryW(wide("nvapi64.dll").as_ptr());
        if lib.is_null() { return Err(-1); }
        let q = GetProcAddress(lib, c"nvapi_QueryInterface".as_ptr() as *const u8);
        if q.is_null() { return Err(-1); }
        let q: extern "C" fn(u32) -> P = std::mem::transmute(q);
        let f = q(id);
        if f.is_null() { Err(-3) } else { Ok(f) }
    }
}

macro_rules! call {
    ($id:expr, fn($($t:ty),*) $(, $a:expr)*) => {{
        let f: extern "C" fn($($t),*) -> i32 = unsafe { std::mem::transmute(query($id)?) };
        f($($a),*)
    }};
}

/// Zeroed buffer with an NVAPI version header and an optional UTF-16 string at `text_at`.
fn buf(size: usize, ver: u32, text: Option<&str>, text_at: usize) -> Vec<u8> {
    let mut b = vec![0u8; size];
    if ver > 0 { b[..4].copy_from_slice(&((size as u32) | (ver << 16)).to_le_bytes()); }
    if let Some(t) = text {
        for (i, c) in t.encode_utf16().take(STR / 2 - 1).enumerate() {
            b[text_at + i * 2..text_at + i * 2 + 2].copy_from_slice(&c.to_le_bytes());
        }
    }
    b
}

fn ok(r: i32) -> Result<(), i32> {
    if r == OK { Ok(()) } else { Err(r) }
}

fn session(save: bool, body: impl FnOnce(P) -> Result<(), i32>) -> Result<(), i32> {
    ok(call!(0x0150E828, fn()))?;
    let mut s: P = std::ptr::null_mut();
    ok(call!(0x0694D52E, fn(*mut P), &mut s))?;
    let r = (|| {
        ok(call!(0x375DBD6B, fn(P), s))?;
        body(s)?;
        if save { ok(call!(0xFCBC7E14, fn(P), s))?; }
        Ok(())
    })();
    let _ = (|| -> Result<(), i32> { call!(0xDAD9CFF8, fn(P), s); Ok(()) })();
    r
}

fn find_app(s: P, exe: &str) -> Result<P, i32> {
    let mut name = buf(STR, 0, Some(exe), 0);
    let mut app = buf(APP_SIZE, 1, None, 0);
    let mut prof: P = std::ptr::null_mut();
    ok(call!(0xEEE566B2, fn(P, *mut u8, *mut P, *mut u8), s, name.as_mut_ptr(), &mut prof, app.as_mut_ptr()))?;
    Ok(prof)
}

fn write(s: P, prof: P, id: u32, value: u32) -> Result<(), i32> {
    let mut set = buf(SET_SIZE, 1, None, 0);
    set[SET_ID..SET_ID + 4].copy_from_slice(&id.to_le_bytes());
    set[SET_VALUE..SET_VALUE + 4].copy_from_slice(&value.to_le_bytes());
    ok(call!(0x8A2CF5F5, fn(P, P, *mut u8, u32, u32), s, prof, set.as_mut_ptr(), 0, 0))
}

fn read(s: P, prof: P, id: u32) -> Result<u32, i32> {
    let mut set = buf(SET_SIZE, 1, None, 0);
    let mut unused = 0u32;
    let r = call!(0xEA99498D, fn(P, P, u32, *mut u8, *mut u32), s, prof, id, set.as_mut_ptr(), &mut unused);
    Ok(if r == OK { u32::from_le_bytes(set[SET_VALUE..SET_VALUE + 4].try_into().unwrap()) } else { 0 })
}

/// (Smooth Motion APIs in effect, 0 if off; Ultra Low Latency on) for `exe`.
pub fn get(exe: &str) -> Result<(u32, bool), i32> {
    let mut value = (0, false);
    session(false, |s| {
        let Ok(prof) = find_app(s, exe) else { return Ok(()) };
        let apis = if read(s, prof, ENABLE)? != 0 { read(s, prof, ENABLED_APIS)? } else { 0 };
        value = (apis, read(s, prof, ULL_ENABLED)? != 0);
        Ok(())
    })?;
    Ok(value)
}

fn create_app(s: P, prof: P, name: &str) -> Result<(), i32> {
    let mut b = buf(APP_SIZE, 1, Some(name), 8);
    ok(call!(0x4347A9DE, fn(P, P, *mut u8), s, prof, b.as_mut_ptr()))
}

fn delete_app(s: P, prof: P, name: &str) -> Result<(), i32> {
    let mut b = buf(STR, 0, Some(name), 0);
    ok(call!(0x2C694BC6, fn(P, P, *mut u8), s, prof, b.as_mut_ptr()))
}

/// Removes old Roblox version paths from the profile so they don't pile up.
fn drop_stale(s: P, prof: P, exe: &str) -> Result<(), i32> {
    const MAX: usize = 64;
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    let keep = exe.replace('\\', "/").to_lowercase();
    let mut arr = vec![0u8; APP_SIZE * MAX];
    for i in 0..MAX { arr[i * APP_SIZE..i * APP_SIZE + 4].copy_from_slice(&((APP_SIZE as u32) | (1 << 16)).to_le_bytes()); }
    let mut count = MAX as u32;
    if call!(0x7FA2173A, fn(P, P, u32, *mut u32, *mut u8), s, prof, 0, &mut count, arr.as_mut_ptr()) != OK { return Ok(()); }
    let apps: Vec<String> = (0..count as usize)
        .map(|i| {
            let raw = &arr[i * APP_SIZE + 8..i * APP_SIZE + 8 + STR];
            from_wide(&raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
        })
        .collect();
    for a in apps {
        let l = a.to_lowercase();
        if a.contains('/') && l.ends_with(&format!("/{name}")) && l != keep { let _ = delete_app(s, prof, &a); }
    }
    Ok(())
}

/// Adds the exact exe path to the profile. The bare exe name belongs to NVIDIA's "Roblox VR"
/// profile, which blocks adding it elsewhere, so it's moved out and back like Profile Inspector does.
fn link(s: P, prof: P, exe: &str) -> Result<(), i32> {
    if find_app(s, exe).is_ok_and(|p| p == prof) { return Ok(()); }
    drop_stale(s, prof, exe)?;
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    let owner = find_app(s, &name).ok().filter(|&o| o != prof);
    let moved = owner.is_some_and(|o| delete_app(s, o, &name).is_ok());
    let r = create_app(s, prof, exe);
    if let (true, Some(o)) = (moved, owner) { let _ = create_app(s, o, &name); }
    r
}

/// Runs in the elevated helper process.
pub fn set(exe: &str, apis: u32, latency: bool) -> i32 {
    let r = session(true, |s| {
        let mut prof: P = std::ptr::null_mut();
        let mut name = buf(STR, 0, Some(PROFILE), 0);
        let mut r = call!(0x7E4A9A0B, fn(P, *mut u8, *mut P), s, name.as_mut_ptr(), &mut prof);
        if r == NO_PROFILE {
            let mut info = buf(PROF_SIZE, 1, Some(PROFILE), 4);
            r = call!(0xCC176068, fn(P, *mut u8, *mut P), s, info.as_mut_ptr(), &mut prof);
        }
        ok(r)?;
        if exe.contains(['\\', '/']) { link(s, prof, exe)? } else { create_app(s, prof, exe)? }
        write(s, prof, ENABLED_APIS, apis)?;
        write(s, prof, ENABLE, (apis != 0) as u32)?;
        write(s, prof, VK_PRESENT, 2)?; // Auto; forcing DXGI presentation can block Vulkan frame generation
        write(s, prof, ULL_CPL, if latency { 2 } else { 0 })?;
        write(s, prof, ULL_ENABLED, latency as u32)?;
        write(s, prof, PRERENDER, latency as u32)
    });
    match r { Ok(()) => OK, Err(e) => e }
}

// ---------- digital vibrance (no admin needed) ----------

fn displays() -> Result<Vec<P>, i32> {
    ok(call!(0x0150E828, fn()))?;
    let mut out = vec![];
    for i in 0..16 {
        let mut h: P = std::ptr::null_mut();
        if call!(0x9ABDD40D, fn(u32, *mut P), i, &mut h) != OK { break; }
        out.push(h);
    }
    Ok(out)
}

/// [version, current, min, max]
fn dvc(h: P) -> Result<[u32; 4], i32> {
    let mut info = [16 | (1 << 16), 0, 0, 0];
    ok(call!(0x4085DE45, fn(P, u32, *mut u32), h, 0, info.as_mut_ptr()))?;
    Ok(info)
}

pub fn vibrance_supported() -> bool {
    displays().is_ok_and(|d| d.iter().any(|&h| dvc(h).is_ok()))
}

/// 0 = driver default (50% in the NVIDIA control panel), 1 = maximum (100%).
// ponytail: off/exit returns to the driver default, not a custom vibrance set in the control panel
pub fn set_vibrance(f: f64) {
    let _ = (|| -> Result<(), i32> {
        for h in displays()? {
            let Ok([_, cur, min, max]) = dvc(h) else { continue };
            let want = (min as f64 + f.clamp(0.0, 1.0) * (max - min) as f64).round() as u32;
            if cur != want { call!(0x172409B4, fn(P, u32, u32), h, 0, want); }
        }
        Ok(())
    })();
}

pub fn gpu() -> Option<String> {
    let class = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    (0..16).filter_map(|i| reg_string(HKLM, &format!(r"{class}\{i:04}"), "DriverDesc")).find(|d| d.to_uppercase().contains("NVIDIA"))
}

/// RTX 40xx/50xx with xx >= 50 (4050..9090).
pub fn capable(gpu: &str) -> bool {
    let g = gpu.to_uppercase();
    let Some(i) = g.find("RTX") else { return false };
    let d: Vec<char> = g[i + 3..].trim_start().chars().take(4).collect();
    d.len() == 4 && ('4'..='9').contains(&d[0]) && d[1] == '0' && ('5'..='9').contains(&d[2]) && d[3] == '0'
}

#[cfg(test)]
mod tests {
    /// Needs an NVIDIA GPU: `cargo test --lib -- --ignored`
    #[test]
    #[ignore]
    fn vibrance_reads_driver_range() {
        let d = super::displays().expect("nvapi");
        assert!(!d.is_empty());
        let [_, cur, min, max] = super::dvc(d[0]).expect("dvc info");
        println!("vibrance level {cur} in {min}..{max}");
        assert!(max > min && (min..=max).contains(&cur));
        super::set_vibrance(1.0);
        let full = super::dvc(d[0]).expect("dvc info")[1];
        super::set_vibrance(0.0);
        assert_eq!(full, max);
        assert_eq!(super::dvc(d[0]).expect("dvc info")[1], min);
    }

    #[test]
    fn capable() {
        assert!(super::capable("NVIDIA GeForce RTX 4080"));
        assert!(super::capable("NVIDIA GeForce RTX 5090"));
        assert!(!super::capable("NVIDIA GeForce RTX 3080"));
        assert!(!super::capable("NVIDIA GeForce GTX 1080"));
    }
}
