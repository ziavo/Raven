#![allow(non_snake_case)]
//! The small message shown on screen when a hotkey is used. Same kind of window as the crosshair overlay:
//! layered, click-through, topmost, never activated. UI thread only.

use crate::backend::{post, Msg};
use crate::crosshair::HIDE_CAPTURE;
use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const SHOW_MS: u64 = 1400;
const ACCENT: [f32; 3] = [57.0, 255.0, 136.0];
const FILL: [f32; 3] = [20.0, 20.0, 24.0];

/// Number of the message on screen. A newer message makes the older one's timer a no-op.
static GEN: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static HWND: Cell<isize> = const { Cell::new(0) };
    static SHOWN: Cell<bool> = const { Cell::new(false) };
    static HIDDEN_FROM_CAPTURE: Cell<bool> = const { Cell::new(false) };
}

#[repr(C)]
struct WNDCLASSW { style: u32, proc_: *const c_void, cls: i32, wnd: i32, inst: *mut c_void, icon: *mut c_void, cursor: *mut c_void, bg: *mut c_void, menu: *const u16, name: *const u16 }
#[repr(C)]
struct BITMAPINFOHEADER { size: u32, w: i32, h: i32, planes: u16, bits: u16, compression: u32, image: u32, xppm: i32, yppm: i32, used: u32, important: u32 }
#[repr(C)]
struct POINT { x: i32, y: i32 }
#[repr(C)]
struct SIZE { cx: i32, cy: i32 }
#[repr(C)]
struct BLEND { op: u8, flags: u8, alpha: u8, format: u8 }
#[repr(C)]
struct RECT { left: i32, top: i32, right: i32, bottom: i32 }

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(c: *const WNDCLASSW) -> u16;
    fn DefWindowProcW(h: *mut c_void, m: u32, w: usize, l: isize) -> isize;
    fn CreateWindowExW(ex: u32, cls: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: *mut c_void, menu: *mut c_void, inst: *mut c_void, param: *mut c_void) -> *mut c_void;
    fn SetWindowDisplayAffinity(h: *mut c_void, affinity: u32) -> i32;
    fn ShowWindow(h: *mut c_void, cmd: i32) -> i32;
    fn SetWindowPos(h: *mut c_void, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn UpdateLayeredWindow(h: *mut c_void, dst: *mut c_void, pos: *const POINT, size: *const SIZE, src: *mut c_void, srcpos: *const POINT, key: u32, blend: *const BLEND, flags: u32) -> i32;
    fn DrawTextW(dc: *mut c_void, text: *const u16, n: i32, rect: *mut RECT, format: u32) -> i32;
    fn GetDpiForSystem() -> u32;
    fn GetSystemMetrics(i: i32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
    fn DeleteDC(dc: *mut c_void) -> i32;
    fn CreateDIBSection(dc: *mut c_void, bmi: *const BITMAPINFOHEADER, usage: u32, bits: *mut *mut c_void, sec: *mut c_void, off: u32) -> *mut c_void;
    fn SelectObject(dc: *mut c_void, o: *mut c_void) -> *mut c_void;
    fn DeleteObject(o: *mut c_void) -> i32;
    fn SetBkMode(dc: *mut c_void, mode: i32) -> i32;
    fn SetTextColor(dc: *mut c_void, color: u32) -> u32;
    fn CreateFontW(h: i32, w: i32, esc: i32, orient: i32, weight: i32, italic: u32, underline: u32, strike: u32, charset: u32, out: u32, clip: u32, quality: u32, pitch: u32, face: *const u16) -> *mut c_void;
}

fn hwnd() -> *mut c_void {
    let h = HWND.get();
    if h != 0 { return h as *mut c_void; }
    let name = crate::win::wide("RavenToast");
    unsafe {
        let wc = WNDCLASSW { style: 0, proc_: DefWindowProcW as *const c_void, cls: 0, wnd: 0, inst: null_mut(), icon: null_mut(), cursor: null_mut(), bg: null_mut(), menu: null(), name: name.as_ptr() };
        RegisterClassW(&wc);
        // layered | click-through | toolwindow | topmost | noactivate
        let h = CreateWindowExW(0x80000 | 0x20 | 0x80 | 0x8 | 0x8000000, name.as_ptr(), name.as_ptr(), 0x80000000, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null_mut());
        HWND.set(h as isize);
        h
    }
}

/// Distance outside (positive) or inside (negative) a horizontal capsule from (x0, y) to (x1, y).
fn capsule(px: f32, py: f32, x0: f32, x1: f32, y: f32, r: f32) -> f32 {
    ((px - px.clamp(x0, x1)).hypot(py - y)) - r
}

/// Shows `text`, or replaces the message already on screen, and starts its one-shot hide timer.
pub fn show(text: &str) {
    let h = hwnd();
    if h.is_null() { return; }
    let n = GEN.fetch_add(1, Ordering::AcqRel) + 1;
    let label = crate::win::wide(text);
    unsafe {
        let s = GetDpiForSystem().max(96) as f32 / 96.0;
        let px = |v: f32| (v * s).round() as i32;
        let mem = CreateCompatibleDC(null_mut());
        let face = crate::win::wide("Segoe UI");
        let font = CreateFontW(-px(15.0), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr()); // ANTIALIASED_QUALITY: grey, not ClearType
        let old_font = SelectObject(mem, font);
        const FLAGS: u32 = 0x20 | 0x800; // DT_SINGLELINE | DT_NOPREFIX
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        DrawTextW(mem, label.as_ptr(), -1, &mut r, FLAGS | 0x400); // DT_CALCRECT
        let (tw, th) = (r.right - r.left, r.bottom - r.top);
        let (pad, dot, gap, height) = (px(18.0), px(8.0), px(10.0), px(38.0));
        let width = pad * 2 + dot + gap + tw;
        let bmi = BITMAPINFOHEADER { size: 40, w: width, h: -height, planes: 1, bits: 32, compression: 0, image: 0, xppm: 0, yppm: 0, used: 0, important: 0 };
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem, &bmi, 0, &mut bits, null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            SelectObject(mem, old_font);
            DeleteObject(font);
            DeleteDC(mem);
            return;
        }
        let old_dib = SelectObject(mem, dib);
        // White text on the zeroed bitmap: the grey level of each pixel is how much of it is text.
        SetBkMode(mem, 1);
        SetTextColor(mem, 0xFFFFFF);
        let mut at = RECT { left: pad + dot + gap, top: (height - th) / 2, right: width, bottom: height };
        DrawTextW(mem, label.as_ptr(), -1, &mut at, FLAGS);
        let buf = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
        let (rad, dr) = (height as f32 / 2.0, dot as f32 / 2.0);
        let dot_x = pad as f32 + dr;
        for y in 0..height {
            for x in 0..width {
                let d = &mut buf[((y * width + x) * 4) as usize..][..4];
                let text_cov = d[1] as f32 / 255.0;
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let pill = (0.5 - capsule(fx, fy, rad, width as f32 - rad, rad, rad)).clamp(0.0, 1.0);
                let dot_cov = (0.5 - ((fx - dot_x).hypot(fy - rad) - dr)).clamp(0.0, 1.0);
                // premultiplied: start with the pill, put the accent dot over it, then the white text
                let mut a = 0.9 * pill;
                let mut c = FILL.map(|v| v * a);
                for (src, cov) in [(ACCENT, dot_cov * pill), ([255.0; 3], text_cov * pill)] {
                    for i in 0..3 { c[i] = src[i] * cov + c[i] * (1.0 - cov); }
                    a = cov + a * (1.0 - cov);
                }
                d.copy_from_slice(&[c[2].round() as u8, c[1].round() as u8, c[0].round() as u8, (a * 255.0).round() as u8]);
            }
        }
        let hide = HIDE_CAPTURE.load(Ordering::Relaxed);
        if HIDDEN_FROM_CAPTURE.replace(hide) != hide { SetWindowDisplayAffinity(h, if hide { 0x11 } else { 0 }); }
        let screen_w = GetSystemMetrics(0);
        let pos = POINT { x: (screen_w - width) / 2, y: px(80.0) };
        let blend = BLEND { op: 0, flags: 0, alpha: 255, format: 1 };
        UpdateLayeredWindow(h, null_mut(), &pos, &SIZE { cx: width, cy: height }, mem, &POINT { x: 0, y: 0 }, 0, &blend, 2);
        if !SHOWN.replace(true) { ShowWindow(h, 4); } // SW_SHOWNOACTIVATE
        SetWindowPos(h, -1, 0, 0, 0, 0, 0x1 | 0x2 | 0x10);
        SelectObject(mem, old_dib);
        SelectObject(mem, old_font);
        DeleteObject(dib);
        DeleteObject(font);
        DeleteDC(mem);
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(SHOW_MS));
        if GEN.load(Ordering::Acquire) == n { post(Msg::ToastHide(n)); }
    });
}

/// Hides message `n`, unless a newer one has replaced it.
pub fn hide(n: u64) {
    if GEN.load(Ordering::Acquire) != n || !SHOWN.replace(false) { return; }
    unsafe { ShowWindow(HWND.get() as *mut c_void, 0); }
}
