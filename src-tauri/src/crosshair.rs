#![allow(non_snake_case)]

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::ptr::{null, null_mut};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Xh {
    pub on: bool,
    pub color: String,
    pub opacity: f64,
    pub smooth: bool,
    pub lines: bool,
    pub length: f64,
    pub thickness: f64,
    pub gap: f64,
    pub rotation: f64,
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
    pub dot: bool,
    pub dot_size: f64,
    pub dot_square: bool,
    pub circle: bool,
    pub radius: f64,
    pub circle_thickness: f64,
    pub outline: bool,
    pub outline_width: f64,
    pub outline_color: String,
    pub outline_opacity: f64,
    pub pos: String,
    pub off_x: f64,
    pub off_y: f64,
    pub x: f64,
    pub y: f64,
}

impl Default for Xh {
    fn default() -> Self {
        Xh {
            on: false, color: "#39ff88".into(), opacity: 1.0, smooth: false,
            lines: true, length: 7.0, thickness: 2.0, gap: 4.0, rotation: 0.0,
            top: true, bottom: true, left: true, right: true,
            dot: false, dot_size: 2.0, dot_square: true,
            circle: false, radius: 12.0, circle_thickness: 1.5,
            outline: true, outline_width: 1.0, outline_color: "#000000".into(), outline_opacity: 0.85,
            pos: "center".into(), off_x: 0.0, off_y: 0.0, x: -1.0, y: -1.0,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    pub cfg: Xh,
}

/// Straight-alpha RGBA, square, side = 2 * half. The aim point is the corner between the four middle pixels.
pub struct Image {
    pub half: usize,
    pub px: Vec<u8>,
}

impl Image {
    pub fn side(&self) -> usize {
        self.half * 2
    }
}

fn color(hex: &str, alpha: f64) -> [f64; 4] {
    let h = hex.trim_start_matches('#');
    let c = |i: usize| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0) as f64;
    let (r, g, b) = if h.len() == 6 { (c(0), c(2), c(4)) } else { (0.0, 255.0, 0.0) };
    [r, g, b, alpha.clamp(0.0, 1.0)]
}

struct Rect(f64, f64, f64, f64); // left, top, right, bottom

pub fn render(x: &Xh) -> Image {
    let mut e: f64 = 1.0;
    if x.lines { e = e.max(x.gap + x.length); }
    if x.circle { e = e.max(x.radius + x.circle_thickness); }
    if x.dot { e = e.max(x.dot_size); }
    let half = ((e + if x.outline { x.outline_width } else { 0.0 }) * 1.42).ceil() as usize + 2;
    let mut img = Image { half, px: vec![0; half * half * 16] };
    let (t, gp, len) = (x.thickness, x.gap, x.length);
    let mut rects = vec![];
    if x.lines && len > 0.0 {
        if x.right { rects.push(Rect(gp, -t / 2.0, gp + len, t / 2.0)); }
        if x.left { rects.push(Rect(-gp - len, -t / 2.0, -gp, t / 2.0)); }
        if x.top { rects.push(Rect(-t / 2.0, -gp - len, t / 2.0, -gp)); }
        if x.bottom { rects.push(Rect(-t / 2.0, gp, t / 2.0, gp + len)); }
    }
    if x.outline { pass(&mut img, x, &rects, color(&x.outline_color, x.outline_opacity), x.outline_width); }
    pass(&mut img, x, &rects, color(&x.color, x.opacity), 0.0);
    img
}

fn pass(img: &mut Image, x: &Xh, rects: &[Rect], c: [f64; 4], o: f64) {
    let d = x.dot_size;
    let mut shapes: Vec<Rect> = rects.iter().map(|r| Rect(r.0 - o, r.1 - o, r.2 + o, r.3 + o)).collect();
    if x.dot && x.dot_square { shapes.push(Rect(-d / 2.0 - o, -d / 2.0 - o, d / 2.0 + o, d / 2.0 + o)); }
    if !shapes.is_empty() {
        let th = -x.rotation.to_radians();
        let (cs, sn) = (th.cos(), th.sin());
        let hit = |px: f64, py: f64| {
            let (u, v) = (px * cs - py * sn, px * sn + py * cs);
            shapes.iter().any(|r| u >= r.0 && u < r.2 && v >= r.1 && v < r.3)
        };
        let smooth = x.smooth;
        paint(img, c, |dx, dy| {
            if !smooth { return if hit(dx, dy) { 1.0 } else { 0.0 }; }
            // 4x4 supersampling on a grid mirror-symmetric around the aim point
            let mut n = 0;
            for a in 0..4 { for b in 0..4 { if hit(dx + (a as f64 - 1.5) / 4.0, dy + (b as f64 - 1.5) / 4.0) { n += 1; } } }
            n as f64 / 16.0
        });
    }
    if x.dot && !x.dot_square { ring(img, f64::NEG_INFINITY, d / 2.0 + o, c, true); } // hard-edged small discs are squares
    if x.circle { ring(img, x.radius - x.circle_thickness / 2.0 - o, x.radius + x.circle_thickness / 2.0 + o, c, x.smooth); }
}

fn ring(img: &mut Image, rin: f64, rout: f64, c: [f64; 4], smooth: bool) {
    paint(img, c, |dx, dy| {
        let dist = (dx * dx + dy * dy).sqrt();
        if smooth { ((dist - rin).min(rout - dist) + 0.5).clamp(0.0, 1.0) } else if dist >= rin && dist <= rout { 1.0 } else { 0.0 }
    });
}

/// Composites c "over" the image; coverage gets pixel-center offsets from the aim point.
fn paint(img: &mut Image, c: [f64; 4], coverage: impl Fn(f64, f64) -> f64) {
    let (side, half) = (img.side(), img.half as f64);
    for y in 0..side {
        for i in 0..side {
            let cov = coverage(i as f64 + 0.5 - half, y as f64 + 0.5 - half);
            if cov <= 0.0 { continue; }
            let k = (y * side + i) * 4;
            let p = &mut img.px[k..k + 4];
            let a = c[3] * cov;
            let da = p[3] as f64 / 255.0;
            let oa = a + da * (1.0 - a);
            if oa <= 0.0 { continue; }
            for ch in 0..3 { p[ch] = ((c[ch] * a + p[ch] as f64 * da * (1.0 - a)) / oa).round() as u8; }
            p[3] = (oa * 255.0).round() as u8;
        }
    }
}

pub fn png_data_url(x: &Xh) -> String {
    let img = render(x);
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, img.side() as u32, img.side() as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = enc.write_header() { let _ = w.write_image_data(&img.px); }
    }
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out))
}

// ---------- click-through overlay window ----------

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

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(c: *const WNDCLASSW) -> u16;
    fn DefWindowProcW(h: *mut c_void, m: u32, w: usize, l: isize) -> isize;
    fn CreateWindowExW(ex: u32, cls: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: *mut c_void, menu: *mut c_void, inst: *mut c_void, param: *mut c_void) -> *mut c_void;
    fn SetWindowDisplayAffinity(h: *mut c_void, affinity: u32) -> i32;
    fn ShowWindow(h: *mut c_void, cmd: i32) -> i32;
    fn SetWindowPos(h: *mut c_void, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn UpdateLayeredWindow(h: *mut c_void, dst: *mut c_void, pos: *const POINT, size: *const SIZE, src: *mut c_void, srcpos: *const POINT, key: u32, blend: *const BLEND, flags: u32) -> i32;
    fn GetDC(h: *mut c_void) -> *mut c_void;
    fn ReleaseDC(h: *mut c_void, dc: *mut c_void) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
    fn CreateDIBSection(dc: *mut c_void, bmi: *const BITMAPINFOHEADER, usage: u32, bits: *mut *mut c_void, sec: *mut c_void, off: u32) -> *mut c_void;
    fn SelectObject(dc: *mut c_void, o: *mut c_void) -> *mut c_void;
    fn DeleteObject(o: *mut c_void) -> i32;
    fn DeleteDC(dc: *mut c_void) -> i32;
}

/// Must be created and updated on the main (UI) thread.
pub struct Overlay(isize);

impl Overlay {
    pub fn new() -> Overlay {
        let name = crate::win::wide("RavenCrosshair");
        unsafe {
            let wc = WNDCLASSW { style: 0, proc_: DefWindowProcW as *const c_void, cls: 0, wnd: 0, inst: null_mut(), icon: null_mut(), cursor: null_mut(), bg: null_mut(), menu: null(), name: name.as_ptr() };
            RegisterClassW(&wc);
            // layered | click-through | toolwindow | topmost | noactivate
            let h = CreateWindowExW(0x80000 | 0x20 | 0x80 | 0x8 | 0x8000000, name.as_ptr(), name.as_ptr(), 0x80000000, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null_mut());
            SetWindowDisplayAffinity(h, 0x11);
            Overlay(h as isize)
        }
    }

    fn hwnd(&self) -> *mut c_void {
        self.0 as *mut c_void
    }

    pub fn show(&self, img: &Image, cx: i32, cy: i32) {
        let side = img.side() as i32;
        unsafe {
            let screen = GetDC(null_mut());
            let mem = CreateCompatibleDC(screen);
            let bmi = BITMAPINFOHEADER { size: 40, w: side, h: -side, planes: 1, bits: 32, compression: 0, image: 0, xppm: 0, yppm: 0, used: 0, important: 0 };
            let mut bits: *mut c_void = null_mut();
            let dib = CreateDIBSection(mem, &bmi, 0, &mut bits, null_mut(), 0);
            if !dib.is_null() && !bits.is_null() {
                let dst = std::slice::from_raw_parts_mut(bits as *mut u8, img.px.len());
                for (d, s) in dst.chunks_exact_mut(4).zip(img.px.chunks_exact(4)) {
                    let a = s[3] as u32;
                    d[0] = (s[2] as u32 * a / 255) as u8; // premultiplied BGRA
                    d[1] = (s[1] as u32 * a / 255) as u8;
                    d[2] = (s[0] as u32 * a / 255) as u8;
                    d[3] = s[3];
                }
                let old = SelectObject(mem, dib);
                let pos = POINT { x: cx - img.half as i32, y: cy - img.half as i32 };
                let size = SIZE { cx: side, cy: side };
                let blend = BLEND { op: 0, flags: 0, alpha: 255, format: 1 };
                UpdateLayeredWindow(self.hwnd(), screen, &pos, &size, mem, &POINT { x: 0, y: 0 }, 0, &blend, 2);
                SelectObject(mem, old);
                DeleteObject(dib);
            }
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            ShowWindow(self.hwnd(), 4); // SW_SHOWNOACTIVATE
        }
        self.keep_on_top();
    }

    pub fn hide(&self) {
        unsafe { ShowWindow(self.hwnd(), 0); }
    }

    pub fn keep_on_top(&self) {
        unsafe { SetWindowPos(self.hwnd(), -1, 0, 0, 0, 0, 0x1 | 0x2 | 0x10); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symmetric(x: &Xh) -> bool {
        let img = render(x);
        let s = img.side();
        let a = |i: usize, y: usize| img.px[(y * s + i) * 4 + 3] as i32;
        (0..s).all(|y| (0..s).all(|i| (a(i, y) - a(s - 1 - i, s - 1 - y)).abs() <= 1))
    }

    #[test]
    fn even_shapes_are_centered() {
        assert!(symmetric(&Xh::default()));
        assert!(symmetric(&Xh { rotation: 45.0, smooth: true, ..Xh::default() }));
        assert!(symmetric(&Xh { lines: false, circle: true, dot: true, dot_square: false, dot_size: 4.0, ..Xh::default() }));
    }
}
