#![allow(non_snake_case)]

use base64::Engine;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::Duration;

pub const MAX_LAYERS: usize = 32;
pub const MAX_IMAGE: usize = 128;
pub const HISTORY_CAP: usize = 100;
pub const COALESCE_MS: u64 = 500;
pub const FPS: u64 = 30;

const DEFAULT_COLOR: &str = "#39ff88";

// ---------- model ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Lines,
    Dot,
    Circle,
    Image,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s { "lines" => Kind::Lines, "dot" => Kind::Dot, "circle" => Kind::Circle, "image" => Kind::Image, _ => return None })
    }

    fn label(self) -> &'static str {
        match self { Kind::Lines => "Lines", Kind::Dot => "Dot", Kind::Circle => "Circle", Kind::Image => "Image" }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimKind {
    #[default]
    None,
    Pulse,
    Spin,
    Breathe,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Anim {
    pub kind: AnimKind,
    pub speed: f64,
    pub amount: f64,
}

impl Default for Anim {
    fn default() -> Self {
        Anim { kind: AnimKind::None, speed: 1.0, amount: 0.5 }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Outline {
    pub on: bool,
    pub width: f64,
    pub color: String,
    pub opacity: f64,
}

impl Default for Outline {
    fn default() -> Self {
        Outline { on: true, width: 1.0, color: "#000000".into(), opacity: 0.85 }
    }
}

/// A decoded picture for image layers. `png` is what gets saved, `px` straight-alpha RGBA what gets drawn.
#[derive(Debug)]
pub struct Pic {
    png: Vec<u8>,
    pub w: usize,
    pub h: usize,
    px: Vec<u8>,
}

impl PartialEq for Pic {
    fn eq(&self, o: &Pic) -> bool {
        self.png == o.png
    }
}

mod b64 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<Arc<Pic>>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(p) => s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(&p.png)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Arc<Pic>>, D::Error> {
        let s = Option::<String>::deserialize(d)?;
        Ok(s.and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok()).and_then(|b| pic_from_png(b).ok()).map(Arc::new))
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub kind: Kind,
    pub visible: bool,
    pub color: String,
    pub opacity: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub outline: Outline,
    pub length: f64,
    pub thickness: f64,
    pub gap: f64,
    pub rotation: f64,
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
    pub size: f64,
    pub square: bool,
    pub radius: f64,
    pub scale: f64,
    pub anim: Anim,
    #[serde(rename = "data", with = "b64", skip_serializing_if = "Option::is_none")]
    pub img: Option<Arc<Pic>>,
}

impl Default for Layer {
    fn default() -> Self {
        Layer {
            id: 0, name: "Lines".into(), kind: Kind::Lines, visible: true, color: DEFAULT_COLOR.into(), opacity: 1.0,
            offset_x: 0.0, offset_y: 0.0, outline: Outline::default(),
            length: 7.0, thickness: 2.0, gap: 4.0, rotation: 0.0, top: true, bottom: true, left: true, right: true,
            size: 2.0, square: true, radius: 12.0, scale: 1.0, anim: Anim::default(), img: None,
        }
    }
}

fn hex_ok(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn num(v: &Value) -> Result<f64, String> {
    v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| "Expected a number".to_string())
}

fn flag(v: &Value) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| "Expected true or false".to_string())
}

fn text(v: &Value) -> Result<String, String> {
    v.as_str().map(String::from).ok_or_else(|| "Expected text".to_string())
}

impl Layer {
    pub fn new(kind: Kind, id: u32, color: &str) -> Layer {
        let mut l = Layer { id, kind, name: kind.label().into(), ..Layer::default() };
        if hex_ok(color) { l.color = color.to_lowercase(); }
        if kind == Kind::Circle { l.thickness = 1.5; }
        l
    }

    pub fn has_image(&self) -> bool {
        self.img.is_some()
    }

    /// Distance from the layer centre to its far edge, before outline and animation.
    fn extent(&self) -> f64 {
        match self.kind {
            Kind::Lines => (self.gap + self.length).max(self.thickness / 2.0),
            Kind::Dot => self.size,
            Kind::Circle => self.radius + self.thickness,
            Kind::Image => self.img.as_ref().map_or(0.0, |p| (p.w as f64).hypot(p.h as f64) / 2.0 * self.scale),
        }
    }

    fn max_scale(&self) -> f64 {
        if self.anim.kind == AnimKind::Pulse { 1.0 + 0.5 * self.anim.amount } else { 1.0 }
    }

    /// Whether this layer changes from frame to frame.
    pub fn live(&self) -> bool {
        self.visible && self.drawable() && match self.anim.kind {
            AnimKind::None => false,
            AnimKind::Spin => self.anim.speed > 0.0,
            AnimKind::Pulse | AnimKind::Breathe => self.anim.speed > 0.0 && self.anim.amount > 0.0,
        }
    }

    fn drawable(&self) -> bool {
        self.kind != Kind::Image || self.img.is_some()
    }

    pub fn clamp(&mut self) {
        let c = |v: &mut f64, lo: f64, hi: f64| *v = if v.is_finite() { v.clamp(lo, hi) } else { lo };
        c(&mut self.opacity, 0.0, 1.0);
        c(&mut self.offset_x, -500.0, 500.0);
        c(&mut self.offset_y, -500.0, 500.0);
        c(&mut self.length, 0.0, 120.0);
        c(&mut self.thickness, 0.5, 24.0);
        c(&mut self.gap, 0.0, 120.0);
        c(&mut self.rotation, -720.0, 720.0);
        self.rotation = self.rotation.rem_euclid(360.0);
        c(&mut self.size, 1.0, 64.0);
        c(&mut self.radius, 1.0, 200.0);
        c(&mut self.scale, 0.25, 4.0);
        c(&mut self.outline.width, 0.0, 16.0);
        c(&mut self.outline.opacity, 0.0, 1.0);
        c(&mut self.anim.speed, 0.1, 4.0);
        c(&mut self.anim.amount, 0.0, 1.0);
        if !hex_ok(&self.color) { self.color = DEFAULT_COLOR.into(); }
        if !hex_ok(&self.outline.color) { self.outline.color = "#000000".into(); }
        self.color.make_ascii_lowercase();
        self.outline.color.make_ascii_lowercase();
        self.name = clean_name(&self.name, 40);
        if self.name.is_empty() { self.name = self.kind.label().into(); }
    }

    /// Sets one field by its JSON name. Nothing changes on error.
    pub fn set(&mut self, k: &str, v: &Value) -> Result<(), String> {
        match k {
            "name" => self.name = text(v)?,
            "visible" => self.visible = flag(v)?,
            "color" => { let s = text(v)?; if !hex_ok(&s) { return Err("Colors look like #39ff88".into()); } self.color = s; }
            "opacity" => self.opacity = num(v)?,
            "offsetX" => self.offset_x = num(v)?,
            "offsetY" => self.offset_y = num(v)?,
            "outline.on" => self.outline.on = flag(v)?,
            "outline.width" => self.outline.width = num(v)?,
            "outline.color" => { let s = text(v)?; if !hex_ok(&s) { return Err("Colors look like #000000".into()); } self.outline.color = s; }
            "outline.opacity" => self.outline.opacity = num(v)?,
            "length" => self.length = num(v)?,
            "thickness" => self.thickness = num(v)?,
            "gap" => self.gap = num(v)?,
            "rotation" => self.rotation = num(v)?,
            "top" => self.top = flag(v)?,
            "bottom" => self.bottom = flag(v)?,
            "left" => self.left = flag(v)?,
            "right" => self.right = flag(v)?,
            "size" => self.size = num(v)?,
            "square" => self.square = flag(v)?,
            "radius" => self.radius = num(v)?,
            "scale" => self.scale = num(v)?,
            "anim.kind" => {
                self.anim.kind = match text(v)?.as_str() {
                    "none" => AnimKind::None, "pulse" => AnimKind::Pulse, "spin" => AnimKind::Spin, "breathe" => AnimKind::Breathe,
                    _ => return Err("Animation is none, pulse, spin or breathe".into()),
                };
            }
            "anim.speed" => self.anim.speed = num(v)?,
            "anim.amount" => self.anim.amount = num(v)?,
            _ => return Err(format!("Unknown layer field {k}")),
        }
        self.clamp();
        Ok(())
    }

    /// The layer as the interface sees it: flat, without the image bytes.
    pub fn ui(&self) -> Value {
        let mut slim = self.clone();
        slim.img = None;
        let mut v = serde_json::to_value(&slim).unwrap_or_default();
        if let Some(o) = v.as_object_mut() { o.insert("hasImage".into(), json!(self.has_image())); }
        v
    }
}

pub fn clean_name(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() && *c != '|').take(max).collect::<String>().trim().to_string()
}

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Xh {
    pub on: bool,
    pub smooth: bool,
    pub pos: String,
    pub off_x: f64,
    pub off_y: f64,
    pub x: f64,
    pub y: f64,
    pub layers: Vec<Layer>,
}

impl Default for Xh {
    fn default() -> Self {
        Xh { on: false, smooth: false, pos: "center".into(), off_x: 0.0, off_y: 0.0, x: -1.0, y: -1.0, layers: vec![Layer::new(Kind::Lines, 1, DEFAULT_COLOR)] }
    }
}

/// The 1.x crosshair: one flat record, saved in settings.txt before layers existed.
#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Flat {
    on: bool,
    color: String,
    opacity: f64,
    smooth: bool,
    lines: bool,
    length: f64,
    thickness: f64,
    gap: f64,
    rotation: f64,
    top: bool,
    bottom: bool,
    left: bool,
    right: bool,
    dot: bool,
    dot_size: f64,
    dot_square: bool,
    circle: bool,
    radius: f64,
    circle_thickness: f64,
    outline: bool,
    outline_width: f64,
    outline_color: String,
    outline_opacity: f64,
    pos: String,
    off_x: f64,
    off_y: f64,
    x: f64,
    y: f64,
}

impl Default for Flat {
    fn default() -> Self {
        Flat {
            on: false, color: DEFAULT_COLOR.into(), opacity: 1.0, smooth: false,
            lines: true, length: 7.0, thickness: 2.0, gap: 4.0, rotation: 0.0, top: true, bottom: true, left: true, right: true,
            dot: false, dot_size: 2.0, dot_square: true, circle: false, radius: 12.0, circle_thickness: 1.5,
            outline: true, outline_width: 1.0, outline_color: "#000000".into(), outline_opacity: 0.85,
            pos: "center".into(), off_x: 0.0, off_y: 0.0, x: -1.0, y: -1.0,
        }
    }
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Body {
    on: bool,
    smooth: bool,
    pos: String,
    off_x: f64,
    off_y: f64,
    x: f64,
    y: f64,
    layers: Vec<Layer>,
}

impl Default for Body {
    fn default() -> Self {
        let d = Xh::default();
        Body { on: d.on, smooth: d.smooth, pos: d.pos, off_x: d.off_x, off_y: d.off_y, x: d.x, y: d.y, layers: vec![] }
    }
}

impl<'de> Deserialize<'de> for Xh {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Xh, D::Error> {
        Ok(Xh::from_json(&Value::deserialize(d)?))
    }
}

impl Xh {
    /// Reads a saved crosshair in either the layer format or the old flat one.
    pub fn from_json(v: &Value) -> Xh {
        if v.get("layers").is_some_and(Value::is_array) {
            let b: Body = serde_json::from_value(v.clone()).unwrap_or_default();
            let mut x = Xh { on: b.on, smooth: b.smooth, pos: b.pos, off_x: b.off_x, off_y: b.off_y, x: b.x, y: b.y, layers: b.layers };
            x.normalize();
            x
        } else {
            Xh::from_flat(v)
        }
    }

    /// Converts a 1.x flat crosshair: lines, dot and circle layers (those that were on), in that order.
    pub fn from_flat(v: &Value) -> Xh {
        let f: Flat = serde_json::from_value(v.clone()).unwrap_or_default();
        let mut x = Xh { on: f.on, smooth: f.smooth, pos: f.pos.clone(), off_x: f.off_x, off_y: f.off_y, x: f.x, y: f.y, layers: vec![] };
        let base = |kind: Kind, id: u32| {
            let mut l = Layer::new(kind, id, &f.color);
            l.opacity = f.opacity;
            l.outline = Outline { on: f.outline, width: f.outline_width, color: f.outline_color.clone(), opacity: f.outline_opacity };
            l
        };
        if f.lines || !(f.dot || f.circle) {
            let mut l = base(Kind::Lines, 1);
            (l.length, l.thickness, l.gap, l.rotation) = (f.length, f.thickness, f.gap, f.rotation);
            (l.top, l.bottom, l.left, l.right) = (f.top, f.bottom, f.left, f.right);
            l.visible = f.lines;
            x.layers.push(l);
        }
        if f.dot {
            let mut l = base(Kind::Dot, x.layers.len() as u32 + 1);
            (l.size, l.square) = (f.dot_size, f.dot_square);
            x.layers.push(l);
        }
        if f.circle {
            let mut l = base(Kind::Circle, x.layers.len() as u32 + 1);
            (l.radius, l.thickness) = (f.radius, f.circle_thickness);
            x.layers.push(l);
        }
        x.normalize();
        x
    }

    /// Unique ids, valid values, and never an empty layer list.
    pub fn normalize(&mut self) {
        if self.layers.is_empty() { self.layers.push(Layer { visible: false, ..Layer::new(Kind::Lines, 1, DEFAULT_COLOR) }); }
        self.layers.truncate(MAX_LAYERS);
        let mut seen: Vec<u32> = vec![];
        for i in 0..self.layers.len() {
            if self.layers[i].id == 0 || seen.contains(&self.layers[i].id) {
                self.layers[i].id = seen.iter().chain(self.layers.iter().map(|l| &l.id)).max().copied().unwrap_or(0) + 1;
            }
            seen.push(self.layers[i].id);
            self.layers[i].clamp();
        }
        if self.pos != "custom" { self.pos = "center".into(); }
    }

    pub fn next_id(&self) -> u32 {
        self.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1
    }

    /// `base`, or `base 2`, `base 3`... when taken.
    pub fn fresh_name(&self, base: &str) -> String {
        let taken = |n: &str| self.layers.iter().any(|l| l.name == n);
        if !taken(base) { return base.to_string(); }
        (2..).map(|n| format!("{base} {n}")).find(|n| !taken(n)).unwrap_or_default()
    }

    pub fn layer(&self, id: u32) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }

    /// Shape and look only: position and on/off are not design.
    pub fn design_eq(&self, o: &Xh) -> bool {
        self.smooth == o.smooth && self.layers == o.layers
    }

    pub fn set_design(&mut self, from: &Xh) {
        self.smooth = from.smooth;
        self.layers = from.layers.clone();
    }

    /// Whether the overlay needs a redraw timer.
    #[cfg(test)]
    pub fn animated(&self) -> bool {
        self.on && self.layers.iter().any(Layer::live)
    }

    /// The crosshair as the interface sees it (no image bytes).
    pub fn ui(&self) -> Value {
        json!({
            "on": self.on, "smooth": self.smooth, "pos": self.pos, "offX": self.off_x, "offY": self.off_y, "x": self.x, "y": self.y,
            "layers": self.layers.iter().map(Layer::ui).collect::<Vec<_>>(),
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    pub cfg: Xh,
}

// ---------- undo history ----------

#[derive(Default)]
pub struct History {
    undo: Vec<Xh>,
    redo: Vec<Xh>,
    key: Option<(u32, String)>,
    at: u64,
}

impl History {
    /// Remembers `before`, the crosshair as it was ahead of an edit. Edits to the same field of the same
    /// layer, each within COALESCE_MS of the last, share one step.
    pub fn record(&mut self, before: Xh, key: Option<(u32, String)>, now_ms: u64) {
        if key.is_some() && key == self.key && now_ms.saturating_sub(self.at) <= COALESCE_MS && !self.undo.is_empty() {
            self.at = now_ms;
            return;
        }
        self.undo.push(before);
        if self.undo.len() > HISTORY_CAP { self.undo.remove(0); }
        self.redo.clear();
        self.key = key;
        self.at = now_ms;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The design to go back to, given the current one.
    pub fn undo(&mut self, cur: &Xh) -> Option<Xh> {
        let back = self.undo.pop()?;
        self.redo.push(cur.clone());
        self.key = None;
        Some(back)
    }

    pub fn redo(&mut self, cur: &Xh) -> Option<Xh> {
        let fwd = self.redo.pop()?;
        self.undo.push(cur.clone());
        self.key = None;
        Some(fwd)
    }
}

// ---------- images for image layers ----------

fn png_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = enc.write_header() { let _ = w.write_image_data(rgba); }
    }
    out
}

fn decode_png(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = dec.read_info().map_err(|e| format!("Couldn't read that image: {e}"))?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).map_err(|e| format!("Couldn't read that image: {e}"))?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("Couldn't read that image".into()),
    };
    let mut px = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let s = &buf[y * info.line_size + x * ch..][..ch];
            let d = &mut px[(y * w + x) * 4..][..4];
            match ch {
                1 => d[..3].fill(s[0]),
                2 => { d[..3].fill(s[0]); d[3] = s[1]; }
                3 => d[..3].copy_from_slice(s),
                _ => d.copy_from_slice(s),
            }
        }
    }
    Ok((w, h, px))
}

/// Box filter on premultiplied colour, so transparent edges don't bleed.
fn shrink(w: usize, h: usize, px: &[u8], nw: usize, nh: usize) -> Vec<u8> {
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1).min(h));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1).min(w));
            let (mut sum, mut a_sum, mut n) = ([0f64; 3], 0f64, 0f64);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = &px[(sy * w + sx) * 4..][..4];
                    let a = p[3] as f64;
                    for c in 0..3 { sum[c] += p[c] as f64 * a; }
                    a_sum += a;
                    n += 1.0;
                }
            }
            let d = &mut out[(y * nw + x) * 4..][..4];
            if a_sum > 0.0 { for c in 0..3 { d[c] = (sum[c] / a_sum).round() as u8; } }
            d[3] = (a_sum / n).round() as u8;
        }
    }
    out
}

fn pic_from_png(bytes: Vec<u8>) -> Result<Pic, String> {
    let (w, h, px) = decode_png(&bytes)?;
    Ok(Pic { png: bytes, w, h, px })
}

/// Loads a PNG, shrinks it to fit MAX_IMAGE pixels on its long side, and keeps it as PNG bytes.
pub fn load_pic(path: &str) -> Result<Arc<Pic>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Couldn't open that file: {e}"))?;
    if bytes.len() > 32 << 20 { return Err("That image is too large".into()); }
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G']) { return Err("Only PNG images are supported".into()); }
    let (w, h, px) = decode_png(&bytes)?;
    if w == 0 || h == 0 { return Err("That image is empty".into()); }
    let (w, h, px) = if w.max(h) > MAX_IMAGE {
        let k = MAX_IMAGE as f64 / w.max(h) as f64;
        let (nw, nh) = (((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1));
        (nw, nh, shrink(w, h, &px, nw, nh))
    } else {
        (w, h, px)
    };
    Ok(Arc::new(Pic { png: png_bytes(w as u32, h as u32, &px), w, h, px }))
}

// ---------- rendering ----------

/// Straight-alpha RGBA, square, side = 2 * half. The aim point is the corner between the four middle pixels.
pub struct Image {
    pub half: usize,
    pub px: Vec<u8>,
}

impl Image {
    pub fn new(half: usize) -> Image {
        Image { half, px: vec![0; half * half * 16] }
    }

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

#[derive(Clone, Copy)]
struct Rect(f64, f64, f64, f64); // left, top, right, bottom

/// How an animation bends a layer at one moment.
struct Motion {
    scale: f64,
    spin: f64,
    fade: f64,
}

const STILL: Motion = Motion { scale: 1.0, spin: 0.0, fade: 1.0 };

fn motion(l: &Layer, t: Option<f64>) -> Motion {
    let Some(t) = t.filter(|_| l.live()) else { return STILL };
    let phase = (t * l.anim.speed).fract();
    let a = l.anim.amount;
    match l.anim.kind {
        AnimKind::Pulse => Motion { scale: 1.0 + 0.5 * a * (phase * std::f64::consts::TAU).sin(), ..STILL },
        AnimKind::Breathe => Motion { fade: 1.0 - a * (0.5 - 0.5 * (phase * std::f64::consts::TAU).cos()), ..STILL },
        AnimKind::Spin => Motion { spin: phase * 360.0, ..STILL },
        AnimKind::None => STILL,
    }
}

/// Half the canvas side for this crosshair, large enough for every animation frame.
pub fn half_of(x: &Xh) -> usize {
    let mut r: f64 = 1.42;
    for l in x.layers.iter().filter(|l| l.visible && l.drawable()) {
        let o = if l.outline.on && l.kind != Kind::Image { l.outline.width } else { 0.0 };
        r = r.max((l.extent() + o) * l.max_scale() * 1.42 + l.offset_x.hypot(l.offset_y));
    }
    r.ceil() as usize + 2
}

fn draw_layer(img: &mut Image, l: &Layer, smooth: bool, m: &Motion) {
    if l.kind == Kind::Image { return draw_pic(img, l, smooth, m); }
    if l.outline.on {
        let c = color(&l.outline.color, l.outline.opacity * m.fade);
        fill(img, l, smooth, m, l.outline.width * m.scale, c);
    }
    fill(img, l, smooth, m, 0.0, color(&l.color, l.opacity * m.fade));
}

/// One shape pass: the layer grown by `o` pixels, in colour `c`.
fn fill(img: &mut Image, l: &Layer, smooth: bool, m: &Motion, o: f64, c: [f64; 4]) {
    let s = m.scale;
    let at = (l.offset_x, l.offset_y);
    let ext = (l.extent() * s + o) * 1.42 + 2.0;
    let rot = if l.kind == Kind::Lines { l.rotation } else { 0.0 } + m.spin;
    let mut rects = [Rect(0.0, 0.0, 0.0, 0.0); 4];
    let mut n = 0;
    let mut add = |r: Rect| { rects[n] = r; n += 1; };
    match l.kind {
        Kind::Lines => {
            let (t, gp, len) = (l.thickness * s, l.gap * s, l.length * s);
            if len > 0.0 {
                if l.right { add(Rect(gp - o, -t / 2.0 - o, gp + len + o, t / 2.0 + o)); }
                if l.left { add(Rect(-gp - len - o, -t / 2.0 - o, -gp + o, t / 2.0 + o)); }
                if l.top { add(Rect(-t / 2.0 - o, -gp - len - o, t / 2.0 + o, -gp + o)); }
                if l.bottom { add(Rect(-t / 2.0 - o, gp - o, t / 2.0 + o, gp + len + o)); }
            }
        }
        Kind::Dot if l.square => { let d = l.size * s / 2.0 + o; add(Rect(-d, -d, d, d)); }
        Kind::Dot => return ring(img, at, ext, f64::NEG_INFINITY, l.size * s / 2.0 + o, c, true), // hard-edged small discs are squares
        Kind::Circle => return ring(img, at, ext, (l.radius - l.thickness / 2.0) * s - o, (l.radius + l.thickness / 2.0) * s + o, c, smooth),
        Kind::Image => return,
    }
    if n == 0 { return; }
    let shapes = &rects[..n];
    let th = -rot.to_radians();
    let (cs, sn) = (th.cos(), th.sin());
    let hit = |px: f64, py: f64| {
        let (u, v) = (px * cs - py * sn, px * sn + py * cs);
        shapes.iter().any(|r| u >= r.0 && u < r.2 && v >= r.1 && v < r.3)
    };
    paint(img, c, at, ext, |dx, dy| {
        if !smooth { return if hit(dx, dy) { 1.0 } else { 0.0 }; }
        // 4x4 supersampling on a grid mirror-symmetric around the aim point
        let mut n = 0;
        for a in 0..4 { for b in 0..4 { if hit(dx + (a as f64 - 1.5) / 4.0, dy + (b as f64 - 1.5) / 4.0) { n += 1; } } }
        n as f64 / 16.0
    });
}

fn ring(img: &mut Image, at: (f64, f64), ext: f64, rin: f64, rout: f64, c: [f64; 4], smooth: bool) {
    paint(img, c, at, ext, |dx, dy| {
        let dist = (dx * dx + dy * dy).sqrt();
        if smooth { ((dist - rin).min(rout - dist) + 0.5).clamp(0.0, 1.0) } else if dist >= rin && dist <= rout { 1.0 } else { 0.0 }
    });
}

fn draw_pic(img: &mut Image, l: &Layer, smooth: bool, m: &Motion) {
    let Some(p) = &l.img else { return };
    let k = l.scale * m.scale;
    let (w, h) = (p.w as f64, p.h as f64);
    let th = -m.spin.to_radians();
    let (cs, sn) = (th.cos(), th.sin());
    let alpha = l.opacity * m.fade;
    let texel = |x: i64, y: i64| -> [f64; 4] {
        if x < 0 || y < 0 || x >= p.w as i64 || y >= p.h as i64 { return [0.0; 4]; }
        let t = &p.px[(y as usize * p.w + x as usize) * 4..][..4];
        [t[0] as f64, t[1] as f64, t[2] as f64, t[3] as f64 / 255.0]
    };
    paint_with(img, (l.offset_x, l.offset_y), w.hypot(h) / 2.0 * k + 2.0, |dx, dy| {
        let (u, v) = ((dx * cs - dy * sn) / k + w / 2.0, (dx * sn + dy * cs) / k + h / 2.0);
        let s = if smooth {
            let (fu, fv) = (u - 0.5, v - 0.5);
            let (x0, y0) = (fu.floor(), fv.floor());
            let (ax, ay) = (fu - x0, fv - y0);
            let (mut rgb, mut a) = ([0.0; 3], 0.0);
            for (dx, dy, wt) in [(0, 0, (1.0 - ax) * (1.0 - ay)), (1, 0, ax * (1.0 - ay)), (0, 1, (1.0 - ax) * ay), (1, 1, ax * ay)] {
                let t = texel(x0 as i64 + dx, y0 as i64 + dy);
                a += t[3] * wt;
                for c in 0..3 { rgb[c] += t[c] * t[3] * wt; }
            }
            if a > 0.0 { [rgb[0] / a, rgb[1] / a, rgb[2] / a, a] } else { [0.0; 4] }
        } else {
            texel(u.floor() as i64, v.floor() as i64)
        };
        [s[0], s[1], s[2], s[3] * alpha]
    });
}

/// Paints a flat colour wherever `coverage` (0..1, given offsets from the layer centre) says so.
fn paint(img: &mut Image, c: [f64; 4], at: (f64, f64), ext: f64, coverage: impl Fn(f64, f64) -> f64) {
    paint_with(img, at, ext, |dx, dy| {
        let cov = coverage(dx, dy);
        [c[0], c[1], c[2], c[3] * cov]
    });
}

/// Composites `src` "over" the image for every pixel within `ext` of the layer centre `at`.
fn paint_with(img: &mut Image, at: (f64, f64), ext: f64, src: impl Fn(f64, f64) -> [f64; 4]) {
    let (side, half) = (img.side(), img.half as f64);
    let lo = |c: f64| (half + c - ext).floor().max(0.0) as usize;
    let hi = |c: f64| ((half + c + ext).ceil().max(0.0) as usize).min(side);
    for y in lo(at.1)..hi(at.1) {
        for i in lo(at.0)..hi(at.0) {
            let c = src(i as f64 + 0.5 - half - at.0, y as f64 + 0.5 - half - at.1);
            let a = c[3];
            if a <= 0.0 { continue; }
            let k = (y * side + i) * 4;
            let p = &mut img.px[k..k + 4];
            let da = p[3] as f64 / 255.0;
            let oa = a + da * (1.0 - a);
            if oa <= 0.0 { continue; }
            for ch in 0..3 { p[ch] = ((c[ch] * a + p[ch] as f64 * da * (1.0 - a)) / oa).round() as u8; }
            p[3] = (oa * 255.0).round() as u8;
        }
    }
}

/// `src` over `dst`, both straight alpha and the same size.
fn over(dst: &mut Image, src: &Image) {
    for (d, s) in dst.px.chunks_exact_mut(4).zip(src.px.chunks_exact(4)) {
        let a = s[3] as f64 / 255.0;
        if s[3] == 0 { continue; }
        if s[3] == 255 || d[3] == 0 { d.copy_from_slice(s); continue; }
        let da = d[3] as f64 / 255.0;
        let oa = a + da * (1.0 - a);
        for ch in 0..3 { d[ch] = ((s[ch] as f64 * a + d[ch] as f64 * da * (1.0 - a)) / oa).round() as u8; }
        d[3] = (oa * 255.0).round() as u8;
    }
}

fn compose(x: &Xh, t: Option<f64>) -> Image {
    let mut img = Image::new(half_of(x));
    for l in x.layers.iter().filter(|l| l.visible && l.drawable()) { draw_layer(&mut img, l, x.smooth, &motion(l, t)); }
    img
}

/// The static frame: animations at rest.
pub fn render(x: &Xh) -> Image {
    compose(x, None)
}

/// The crosshair `t` seconds into its animations.
pub fn render_at(x: &Xh, t: f64) -> Image {
    compose(x, Some(t))
}

fn encode(img: &Image) -> (Vec<u8>, u32) {
    let side = img.side() as u32;
    (png_bytes(side, side, &img.px), side)
}

/// PNG of the crosshair at true size, and its side in pixels.
#[allow(dead_code)] // static frame helper, the preview uses shot()
pub fn png(x: &Xh) -> (Vec<u8>, u32) {
    encode(&render(x))
}

/// PNG of the static crosshair scaled up by whole pixels to about 512 px a side, on a transparent background.
/// Empty when nothing is visible.
pub fn png_scaled(x: &Xh) -> Vec<u8> {
    let img = render(x);
    if !img.px.chunks_exact(4).any(|p| p[3] > 0) { return vec![]; }
    let (side, k) = (img.side(), (512 / img.side()).max(1));
    let out_side = side * k;
    let mut px = Vec::with_capacity(out_side * out_side * 4);
    for y in 0..out_side {
        let row = &img.px[(y / k) * side * 4..(y / k + 1) * side * 4];
        for p in row.chunks_exact(4) {
            for _ in 0..k { px.extend_from_slice(p); }
        }
    }
    png_bytes(out_side as u32, out_side as u32, &px)
}

/// Same, `t` seconds into its animations.
#[allow(dead_code)] // for the Designer preview
pub fn png_at(x: &Xh, t: f64) -> (Vec<u8>, u32) {
    encode(&render_at(x, t))
}

// ---------- animated frames ----------

pub fn frame_period() -> Duration {
    Duration::from_millis(1000 / FPS)
}

enum Seg {
    /// Static layers composited once.
    Cached(Image),
    /// An animated layer, drawn fresh every frame.
    Live(usize),
}

/// A crosshair prepared for drawing: static runs of layers are composited once, only animated layers are
/// redrawn per frame, and every buffer is allocated up front and reused.
pub struct Scene {
    xh: Xh,
    segs: Vec<Seg>,
    tmp: Image,
    out: Image,
    animated: bool,
    /// Layer draws since the scene was built, for tests.
    pub draws: u64,
}

impl Scene {
    pub fn new(x: &Xh) -> Scene {
        let half = half_of(x);
        let mut segs = vec![];
        let mut run: Option<Image> = None;
        for (i, l) in x.layers.iter().enumerate().filter(|(_, l)| l.visible && l.drawable()) {
            if l.live() {
                segs.extend(run.take().map(Seg::Cached));
                segs.push(Seg::Live(i));
            } else {
                draw_layer(run.get_or_insert_with(|| Image::new(half)), l, x.smooth, &STILL);
            }
        }
        segs.extend(run.map(Seg::Cached));
        let animated = segs.iter().any(|s| matches!(s, Seg::Live(_)));
        if segs.is_empty() { segs.push(Seg::Cached(Image::new(half))); }
        let (tmp, out) = if animated { (Image::new(half), Image::new(half)) } else { (Image::new(0), Image::new(0)) };
        Scene { xh: x.clone(), segs, tmp, out, animated, draws: 0 }
    }

    pub fn same(&self, x: &Xh) -> bool {
        self.xh == *x
    }

    pub fn animated(&self) -> bool {
        self.animated
    }

    /// The frame `t` seconds in. Static crosshairs always return the same prepared image.
    pub fn frame(&mut self, t: f64) -> &Image {
        if !self.animated {
            return match &self.segs[0] { Seg::Cached(i) => i, Seg::Live(_) => &self.out };
        }
        self.out.px.fill(0);
        for seg in &self.segs {
            match seg {
                Seg::Cached(i) => over(&mut self.out, i),
                Seg::Live(i) => {
                    let l = &self.xh.layers[*i];
                    self.tmp.px.fill(0);
                    draw_layer(&mut self.tmp, l, self.xh.smooth, &motion(l, Some(t)));
                    over(&mut self.out, &self.tmp);
                    self.draws += 1;
                }
            }
        }
        &self.out
    }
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
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
    fn CreateDIBSection(dc: *mut c_void, bmi: *const BITMAPINFOHEADER, usage: u32, bits: *mut *mut c_void, sec: *mut c_void, off: u32) -> *mut c_void;
    fn SelectObject(dc: *mut c_void, o: *mut c_void) -> *mut c_void;
    fn DeleteObject(o: *mut c_void) -> i32;
}

/// The bitmap the window shows. Kept between frames and only rebuilt when the size changes.
struct Surface {
    dib: *mut c_void,
    bits: *mut u8,
    side: i32,
}

/// Must be created and updated on the main (UI) thread.
pub struct Overlay {
    hwnd: isize,
    mem: isize,
    surf: RefCell<Surface>,
    at: Cell<(i32, i32)>,
    visible: Cell<bool>,
    capture: Cell<bool>,
}

/// Whether screen recorders (OBS, screenshots) are blocked from seeing the overlay.
pub static HIDE_CAPTURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

impl Overlay {
    pub fn new() -> Overlay {
        let name = crate::win::wide("RavenCrosshair");
        unsafe {
            let wc = WNDCLASSW { style: 0, proc_: DefWindowProcW as *const c_void, cls: 0, wnd: 0, inst: null_mut(), icon: null_mut(), cursor: null_mut(), bg: null_mut(), menu: null(), name: name.as_ptr() };
            RegisterClassW(&wc);
            // layered | click-through | toolwindow | topmost | noactivate
            let h = CreateWindowExW(0x80000 | 0x20 | 0x80 | 0x8 | 0x8000000, name.as_ptr(), name.as_ptr(), 0x80000000, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null_mut());
            let mem = CreateCompatibleDC(null_mut());
            Overlay { capture: Cell::new(false), hwnd: h as isize, mem: mem as isize, surf: RefCell::new(Surface { dib: null_mut(), bits: null_mut(), side: 0 }), at: Cell::new((i32::MIN, 0)), visible: Cell::new(false) }
        }
    }

    fn hwnd(&self) -> *mut c_void {
        self.hwnd as *mut c_void
    }

    /// Draws `img` centred on (cx, cy). The window is only updated when the pixels or position changed.
    pub fn show(&self, img: &Image, cx: i32, cy: i32) {
        let side = img.side() as i32;
        let mem = self.mem as *mut c_void;
        let pos = (cx - img.half as i32, cy - img.half as i32);
        let mut s = self.surf.borrow_mut();
        unsafe {
            let hide = HIDE_CAPTURE.load(std::sync::atomic::Ordering::Relaxed);
            if self.capture.get() != hide {
                SetWindowDisplayAffinity(self.hwnd(), if hide { 0x11 } else { 0 });
                self.capture.set(hide);
            }
            if s.side != side {
                let bmi = BITMAPINFOHEADER { size: 40, w: side, h: -side, planes: 1, bits: 32, compression: 0, image: 0, xppm: 0, yppm: 0, used: 0, important: 0 };
                let mut bits: *mut c_void = null_mut();
                let dib = CreateDIBSection(mem, &bmi, 0, &mut bits, null_mut(), 0);
                if dib.is_null() || bits.is_null() { return; }
                if !s.dib.is_null() { DeleteObject(s.dib); }
                *s = Surface { dib, bits: bits as *mut u8, side };
                SelectObject(mem, dib);
                self.at.set((i32::MIN, 0));
            }
            let dst = std::slice::from_raw_parts_mut(s.bits, img.px.len());
            let mut changed = false;
            for (d, p) in dst.chunks_exact_mut(4).zip(img.px.chunks_exact(4)) {
                let a = p[3] as u32;
                let new = [(p[2] as u32 * a / 255) as u8, (p[1] as u32 * a / 255) as u8, (p[0] as u32 * a / 255) as u8, p[3]]; // premultiplied BGRA
                if d != new { changed = true; d.copy_from_slice(&new); }
            }
            if !changed && self.at.get() == pos && self.visible.get() { return; }
            let (p, size) = (POINT { x: pos.0, y: pos.1 }, SIZE { cx: side, cy: side });
            let blend = BLEND { op: 0, flags: 0, alpha: 255, format: 1 };
            UpdateLayeredWindow(self.hwnd(), null_mut(), &p, &size, mem, &POINT { x: 0, y: 0 }, 0, &blend, 2);
            if !self.visible.get() { ShowWindow(self.hwnd(), 4); } // SW_SHOWNOACTIVATE
        }
        self.at.set(pos);
        self.visible.set(true);
        self.keep_on_top();
    }

    pub fn hide(&self) {
        if self.visible.replace(false) { unsafe { ShowWindow(self.hwnd(), 0); } }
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

    fn flat(v: Value) -> Xh {
        Xh::from_flat(&v)
    }

    #[test]
    fn even_shapes_are_centered() {
        assert!(symmetric(&Xh::default()));
        let mut spun = Xh { smooth: true, ..Xh::default() };
        spun.layers[0].rotation = 45.0;
        assert!(symmetric(&spun));
        assert!(symmetric(&flat(json!({"lines": false, "circle": true, "dot": true, "dotSquare": false, "dotSize": 4.0}))));
    }

    #[test]
    fn saved_flat_crosshair_becomes_layers() {
        // The crosshair from a real 1.3.0 settings.txt.
        let old = r##"{"on":false,"color":"#2fe6e6","opacity":1.0,"smooth":true,"lines":false,"length":6.0,"thickness":2.0,"gap":3.0,"rotation":0.0,"top":true,"bottom":true,"left":true,"right":true,"dot":true,"dotSize":3.0,"dotSquare":true,"circle":true,"radius":6.0,"circleThickness":2.0,"outline":true,"outlineWidth":1.0,"outlineColor":"#000000","outlineOpacity":0.85,"pos":"center","offX":0.0,"offY":0.0,"x":3840.0,"y":2160.0}"##;
        let x: Xh = serde_json::from_str(old).unwrap();
        assert!(x.smooth && !x.on);
        assert_eq!((x.pos.as_str(), x.x, x.y), ("center", 3840.0, 2160.0));
        let kinds: Vec<Kind> = x.layers.iter().map(|l| l.kind).collect();
        assert_eq!(kinds, [Kind::Dot, Kind::Circle]);
        assert!(x.layers.iter().all(|l| l.visible && l.color == "#2fe6e6" && l.opacity == 1.0 && l.outline.on && l.outline.opacity == 0.85));
        assert_eq!((x.layers[0].size, x.layers[0].square), (3.0, true));
        assert_eq!((x.layers[1].radius, x.layers[1].thickness), (6.0, 2.0));
        let ids: Vec<u32> = x.layers.iter().map(|l| l.id).collect();
        assert_eq!(ids, [1, 2]);

        // Saving writes the new format, and reading that back gives the same crosshair.
        let saved = serde_json::to_string(&x).unwrap();
        assert!(saved.contains("\"layers\""));
        assert_eq!(serde_json::from_str::<Xh>(&saved).unwrap(), x);

        // Nothing enabled: one hidden lines layer, never empty.
        let none = flat(json!({"lines": false, "dot": false, "circle": false, "color": "#ff0000"}));
        assert_eq!(none.layers.len(), 1);
        assert!(!none.layers[0].visible && none.layers[0].kind == Kind::Lines && none.layers[0].color == "#ff0000");

        // Lines first when everything is on.
        let all = flat(json!({"lines": true, "dot": true, "circle": true}));
        assert_eq!(all.layers.iter().map(|l| l.kind).collect::<Vec<_>>(), [Kind::Lines, Kind::Dot, Kind::Circle]);
    }

    fn rec(h: &mut History, x: &mut Xh, id: u32, k: &str, v: f64, t: u64) {
        let before = x.clone();
        x.layers.iter_mut().find(|l| l.id == id).unwrap().set(k, &json!(v)).unwrap();
        h.record(before, Some((id, k.into())), t);
    }

    #[test]
    fn undo_coalesces_a_drag_and_respects_the_gap() {
        let mut h = History::default();
        let mut x = Xh::default();
        x.layers.push(Layer::new(Kind::Dot, 2, "#ffffff"));
        let start = x.clone();
        for (i, v) in [8.0, 9.0, 10.0, 11.0].into_iter().enumerate() { rec(&mut h, &mut x, 1, "length", v, 1000 + i as u64 * 100); }
        assert_eq!(h.undo.len(), 1, "a drag is one step");
        rec(&mut h, &mut x, 1, "length", 12.0, 1400 + 600);
        assert_eq!(h.undo.len(), 2, "a pause starts a new step");
        rec(&mut h, &mut x, 1, "gap", 5.0, 2700);
        assert_eq!(h.undo.len(), 3, "another field is another step");
        rec(&mut h, &mut x, 2, "gap", 5.0, 2800);
        assert_eq!(h.undo.len(), 4, "another layer is another step");
        assert!(!h.can_redo());

        let back = h.undo(&x).unwrap();
        assert!(h.can_redo());
        let again = h.redo(&back).unwrap();
        assert!(again.design_eq(&x));
        while let Some(b) = h.undo(&x) { x = b; }
        assert!(x.design_eq(&start), "undoing everything returns to the start");

        let mut h = History::default();
        for i in 0..(HISTORY_CAP as u64 + 20) { h.record(Xh::default(), None, i); }
        assert_eq!(h.undo.len(), HISTORY_CAP);
    }

    #[test]
    fn animation_scheduling() {
        let mut x = Xh { on: true, ..Xh::default() };
        assert!(!x.animated(), "static crosshairs need no timer");
        x.layers[0].set("anim.kind", &json!("pulse")).unwrap();
        assert!(x.animated());
        x.layers[0].set("anim.amount", &json!(0.0)).unwrap();
        assert!(!x.animated(), "a pulse of zero never changes");
        x.layers[0].set("anim.amount", &json!(0.5)).unwrap();
        x.layers[0].visible = false;
        assert!(!x.animated(), "hidden layers don't animate");
        x.layers[0].visible = true;
        x.on = false;
        assert!(!x.animated(), "no timer while the crosshair is off");
        x.on = true;
        x.layers[0].set("anim.kind", &json!("spin")).unwrap();
        assert!(x.animated());
        assert_eq!(frame_period(), Duration::from_millis(33));

        // Only animated layers are redrawn, and a static scene never redraws.
        let mut y = Xh { on: true, ..Xh::default() };
        y.layers.push(Layer::new(Kind::Circle, 2, "#ff0000"));
        y.layers.push(Layer::new(Kind::Dot, 3, "#ff0000"));
        y.layers[1].set("anim.kind", &json!("breathe")).unwrap();
        let mut s = Scene::new(&y);
        assert!(s.animated());
        assert_eq!(s.segs.len(), 3, "static below, live, static above");
        for i in 0..10 { s.frame(i as f64 / 30.0); }
        assert_eq!(s.draws, 10);
        let mut still = Scene::new(&Xh::default());
        still.frame(1.0);
        assert!(!still.animated() && still.draws == 0);
    }

    #[test]
    fn frames_reuse_their_buffers() {
        let mut x = Xh { on: true, smooth: true, ..Xh::default() };
        x.layers.push(Layer::new(Kind::Circle, 2, "#2fe6e6"));
        x.layers[0].set("anim.kind", &json!("spin")).unwrap();
        x.layers[1].set("anim.kind", &json!("pulse")).unwrap();
        let mut s = Scene::new(&x);
        let first = s.frame(0.0).px.clone();
        let (p, c) = (s.out.px.as_ptr(), s.out.px.capacity());
        let (tp, tc) = (s.tmp.px.as_ptr(), s.tmp.px.capacity());
        let mut moved = false;
        for i in 1..=300 { moved |= s.frame(i as f64 / 30.0).px != first; }
        assert!(moved, "frames differ over time");
        assert_eq!((s.out.px.as_ptr(), s.out.px.capacity()), (p, c));
        assert_eq!((s.tmp.px.as_ptr(), s.tmp.px.capacity()), (tp, tc));
        assert_eq!(s.draws, 301 * 2);
    }

    #[test]
    fn static_scene_matches_a_plain_render() {
        let mut x = Xh { smooth: true, ..Xh::default() };
        x.layers.push(Layer::new(Kind::Dot, 2, "#ffffff"));
        let mut s = Scene::new(&x);
        assert_eq!(s.frame(0.0).px, render(&x).px);
    }

    #[test]
    fn layers_and_images_render() {
        let mut x = Xh::default();
        x.layers[0].set("offsetX", &json!(5.0)).unwrap();
        let img = render(&x);
        assert!(img.px.chunks_exact(4).any(|p| p[3] > 0));
        // A 2x2 picture draws and animates without growing the canvas.
        let px = [255, 0, 0, 255].repeat(4);
        let pic = Pic { png: png_bytes(2, 2, &px), w: 2, h: 2, px };
        let mut l = Layer::new(Kind::Image, 2, "#ffffff");
        l.img = Some(Arc::new(pic));
        l.scale = 3.0;
        l.anim.kind = AnimKind::Spin;
        x.layers.push(l);
        let saved = serde_json::to_string(&x).unwrap();
        let back: Xh = serde_json::from_str(&saved).unwrap();
        assert_eq!(back, x);
        assert!(back.layers[1].has_image() && back.layers[1].ui().get("data").is_none());
        let a = render_at(&x, 0.1);
        assert_eq!(a.half, render(&x).half);
        assert!(a.px.chunks_exact(4).any(|p| p[0] == 255 && p[3] == 255));
    }

    #[test]
    fn png_scaled_is_a_big_png() {
        let mut x = Xh::default();
        let b = png_scaled(&x);
        assert_eq!(&b[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        assert!(b.len() > 200);
        x.layers[0].visible = false;
        assert!(png_scaled(&x).is_empty());
    }
}
