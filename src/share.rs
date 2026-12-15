//! Short share codes like `abbf-0252-gwq4-153f`: a compact binary record, a CRC-8 to catch typos,
//! then Crockford base32 in groups of four. The first byte says what the code holds.

use crate::core::Preset;
use crate::crosshair::{AnimKind, Kind as Shape, Layer, Xh, MAX_LAYERS};
use crate::gamma::N;

const PRESETS: u8 = 0x11; // high nibble: kind, low nibble: format version
const CROSSHAIR: u8 = 0x21;
const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

#[derive(Debug, PartialEq)]
pub enum Kind {
    Presets,
    Crosshair,
}

fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |mut c, &b| {
        c ^= b;
        for _ in 0..8 { c = if c & 0x80 != 0 { (c << 1) ^ 0x07 } else { c << 1 }; }
        c
    })
}

fn to_code(mut bytes: Vec<u8>) -> String {
    bytes.push(crc8(&bytes));
    let (mut out, mut acc, mut bits) = (String::new(), 0u32, 0);
    for b in bytes {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 { out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char); }
    out.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("-")
}

/// Accepts any case, spaces, dashes and the usual look-alikes (i/l → 1, o → 0).
fn from_code(code: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0);
    for ch in code.chars().filter(|c| c.is_ascii_alphanumeric()) {
        let c = match ch.to_ascii_lowercase() { 'i' | 'l' => '1', 'o' => '0', c => c };
        let v = ALPHABET.iter().position(|&a| a as char == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    let crc = out.pop()?;
    (out.len() > 1 && crc8(&out) == crc).then_some(out)
}

/// What a code holds, without fully decoding it. None means it isn't a valid code.
pub fn kind(code: &str) -> Option<Kind> {
    match from_code(code)?.first()? {
        &PRESETS => Some(Kind::Presets),
        &CROSSHAIR => Some(Kind::Crosshair),
        _ => None,
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }
    fn text(&mut self, max: usize) -> Option<String> {
        let n = self.u8()? as usize;
        if n > self.0.len() { return None; }
        let (s, rest) = self.0.split_at(n);
        self.0 = rest;
        let s: String = String::from_utf8_lossy(s).chars().filter(|c| !c.is_control() && *c != '|').take(max).collect();
        Some(s.trim().to_string())
    }
}

fn push_text(out: &mut Vec<u8>, s: &str, max: usize) {
    let s: String = s.chars().take(max).collect();
    out.push(s.len() as u8);
    out.extend_from_slice(s.as_bytes());
}

// ---------- presets: category, then per preset a name, a bitmask of non-zero values, and those values ----------

pub fn encode_presets(cat: &str, presets: &[&Preset]) -> String {
    let mut b = vec![PRESETS];
    push_text(&mut b, cat, 30);
    b.push(presets.len().min(255) as u8);
    for p in presets.iter().take(255) {
        push_text(&mut b, &p.name, 40);
        let vals: Vec<i8> = p.vals.iter().map(|v| (v.clamp(-1.0, 1.0) * 100.0).round() as i8).collect();
        let mask = vals.iter().enumerate().fold(0u16, |m, (i, &v)| if v != 0 { m | 1 << i } else { m });
        b.extend_from_slice(&mask.to_le_bytes());
        b.extend(vals.iter().filter(|&&v| v != 0).map(|&v| v as u8));
    }
    to_code(b)
}

pub fn decode_presets(code: &str) -> Option<Vec<Preset>> {
    let bytes = from_code(code)?;
    let mut r = Reader(&bytes);
    if r.u8()? != PRESETS { return None; }
    let cat = r.text(30)?;
    let count = r.u8()?;
    let mut out = vec![];
    for _ in 0..count {
        let name = r.text(40)?;
        let mask = u16::from_le_bytes([r.u8()?, r.u8()?]);
        let mut vals = [0.0; N];
        for (i, v) in vals.iter_mut().enumerate() {
            if mask & (1 << i) != 0 { *v = (r.u8()? as i8 as f64 / 100.0).clamp(-1.0, 1.0); }
        }
        if !name.is_empty() { out.push(Preset { cat: if cat.is_empty() { "Shared".into() } else { cat.clone() }, name, vals }); }
    }
    (!out.is_empty()).then_some(out)
}

// ---------- crosshair: layers and colours only; position and on/off stay with each person ----------

fn rgb(hex: &str) -> [u8; 3] {
    let h = hex.trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0);
    [p(0), p(2), p(4)]
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn byte(v: f64, scale: f64) -> u8 {
    (v * scale).round().clamp(0.0, 255.0) as u8
}

fn offset(v: f64) -> u8 {
    v.round().clamp(-127.0, 127.0) as i8 as u8
}

/// A crosshair code: smooth flag, how many image layers were left out, then each layer. Image layers
/// are not shared. It carries the creator's name, so importing needs no typing.
pub fn encode_crosshair(x: &Xh, name: &str) -> String {
    let shared: Vec<&Layer> = x.layers.iter().filter(|l| l.kind != Shape::Image).take(MAX_LAYERS).collect();
    let dropped = x.layers.iter().filter(|l| l.kind == Shape::Image).count().min(255) as u8;
    let mut b = vec![CROSSHAIR, x.smooth as u8, dropped, shared.len() as u8];
    for l in shared {
        let flags = [l.visible, l.outline.on, l.square, l.top, l.bottom, l.left, l.right]
            .iter()
            .enumerate()
            .fold(0u8, |f, (i, &on)| if on { f | 1 << i } else { f });
        b.extend([l.kind as u8, flags]);
        b.extend_from_slice(&rgb(&l.color));
        b.extend([byte(l.opacity, 100.0), offset(l.offset_x), offset(l.offset_y), byte(l.outline.width, 4.0)]);
        b.extend_from_slice(&rgb(&l.outline.color));
        b.push(byte(l.outline.opacity, 100.0));
        match l.kind {
            Shape::Lines => {
                b.extend([byte(l.length, 1.0), byte(l.thickness, 4.0), byte(l.gap, 1.0)]);
                b.extend_from_slice(&(l.rotation.round().clamp(0.0, 359.0) as u16).to_le_bytes());
            }
            Shape::Dot => b.push(byte(l.size, 2.0)),
            Shape::Circle => b.extend([byte(l.radius, 1.0), byte(l.thickness, 4.0)]),
            Shape::Image => {}
        }
        b.extend([l.anim.kind as u8, byte(l.anim.speed, 50.0), byte(l.anim.amount, 100.0)]);
    }
    push_text(&mut b, name.trim(), 24);
    // Only custom names are carried: a layer still called "Lines" or "Dot" costs one byte.
    for l in x.layers.iter().filter(|l| l.kind != Shape::Image).take(MAX_LAYERS) {
        push_text(&mut b, if l.name == Layer::new(l.kind, 0, "#000000").name { "" } else { &l.name }, 24);
    }
    to_code(b)
}

/// The crosshair, the name it was shared with if any, and how many image layers it had that weren't shared.
pub fn decode_crosshair(code: &str) -> Option<(Xh, Option<String>, usize)> {
    let bytes = from_code(code)?;
    let mut r = Reader(&bytes);
    if r.u8()? != CROSSHAIR { return None; }
    let smooth = r.u8()? != 0;
    let dropped = r.u8()? as usize;
    let count = r.u8()? as usize;
    if count > MAX_LAYERS { return None; }
    let mut x = Xh { smooth, layers: vec![], ..Xh::default() };
    for id in 1..=count as u32 {
        let kind = [Shape::Lines, Shape::Dot, Shape::Circle].get(r.u8()? as usize).copied()?;
        let f = r.u8()?;
        let on = |i: u8| f & (1 << i) != 0;
        let mut n = || r.u8().map(|v| v as f64);
        let color = hex([n()? as u8, n()? as u8, n()? as u8]);
        let mut l = Layer::new(kind, id, &color);
        l.name = x.fresh_name(&l.name);
        (l.visible, l.outline.on, l.square, l.top, l.bottom, l.left, l.right) = (on(0), on(1), on(2), on(3), on(4), on(5), on(6));
        l.opacity = n()? / 100.0;
        (l.offset_x, l.offset_y) = (n()? as u8 as i8 as f64, n()? as u8 as i8 as f64);
        l.outline.width = n()? / 4.0;
        l.outline.color = hex([n()? as u8, n()? as u8, n()? as u8]);
        l.outline.opacity = n()? / 100.0;
        match kind {
            Shape::Lines => {
                (l.length, l.thickness, l.gap) = (n()?, n()? / 4.0, n()?);
                l.rotation = u16::from_le_bytes([n()? as u8, n()? as u8]) as f64;
            }
            Shape::Dot => l.size = n()? / 2.0,
            Shape::Circle => (l.radius, l.thickness) = (n()?, n()? / 4.0),
            Shape::Image => {}
        }
        l.anim.kind = [AnimKind::None, AnimKind::Pulse, AnimKind::Spin, AnimKind::Breathe].get(n()? as usize).copied()?;
        (l.anim.speed, l.anim.amount) = (n()? / 50.0, n()? / 100.0);
        l.clamp();
        x.layers.push(l);
    }
    let name = Some(r.text(24)?).filter(|n| !n.trim().is_empty());
    for l in x.layers.iter_mut() {
        if r.0.is_empty() { break; }
        let n = r.text(24)?;
        if !n.is_empty() { l.name = n; }
    }
    x.normalize();
    Some((x, name, dropped))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Xh {
        let mut x = Xh { smooth: true, ..Xh::default() };
        x.layers[0].set("rotation", &serde_json::json!(45.0)).unwrap();
        x.layers[0].set("gap", &serde_json::json!(3.0)).unwrap();
        let mut ring = Layer::new(Shape::Circle, 2, "#2fe6e6");
        ring.thickness = 1.5;
        ring.opacity = 0.55;
        ring.offset_x = -4.0;
        ring.anim.kind = AnimKind::Pulse;
        ring.anim.speed = 2.0;
        ring.anim.amount = 0.25;
        ring.name = "Ring".into();
        let mut dot = Layer::new(Shape::Dot, 3, "#ff3b3b");
        dot.size = 3.5;
        dot.square = false;
        dot.visible = false;
        dot.outline.on = false;
        x.layers.extend([ring, dot]);
        x
    }

    #[test]
    fn three_layer_code_round_trips() {
        let x = sample();
        let code = encode_crosshair(&x, "");
        let (back, name, dropped) = decode_crosshair(&code.to_uppercase().replace('-', " ")).expect("decodes");
        assert_eq!((name, dropped), (None, 0));
        assert_eq!(back.layers.len(), 3);
        assert!(back.smooth);
        assert_eq!(encode_crosshair(&back, ""), code);
        let k: Vec<Shape> = back.layers.iter().map(|l| l.kind).collect();
        assert_eq!(k, [Shape::Lines, Shape::Circle, Shape::Dot]);
        assert_eq!((back.layers[0].rotation, back.layers[0].gap, back.layers[0].color.as_str()), (45.0, 3.0, "#39ff88"));
        let ring = &back.layers[1];
        assert_eq!((ring.color.as_str(), ring.thickness, ring.opacity, ring.offset_x, ring.anim.kind, ring.anim.speed, ring.anim.amount), ("#2fe6e6", 1.5, 0.55, -4.0, AnimKind::Pulse, 2.0, 0.25));
        let dot = &back.layers[2];
        assert_eq!((dot.size, dot.square, dot.visible, dot.outline.on), (3.5, false, false, false));
        assert_eq!(kind(&code), Some(Kind::Crosshair));
    }

    #[test]
    fn crosshair_code_carries_the_name_and_skips_images() {
        let mut x = sample();
        x.layers.push(Layer::new(Shape::Image, 4, "#ffffff"));
        let code = encode_crosshair(&x, "Cyan Box");
        let (back, name, dropped) = decode_crosshair(&code).expect("decodes");
        assert_eq!(name.as_deref(), Some("Cyan Box"));
        assert_eq!((back.layers.len(), dropped), (3, 1));
        assert!(code.split('-').count() <= 34, "{code}");
        assert_eq!(back.layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>(), x.layers.iter().filter(|l| l.kind != Shape::Image).map(|l| l.name.clone()).collect::<Vec<_>>());
    }

    #[test]
    fn code_with_only_images_still_opens() {
        let x = Xh { layers: vec![Layer::new(Shape::Image, 1, "#ffffff")], ..Xh::default() };
        let (back, _, dropped) = decode_crosshair(&encode_crosshair(&x, "")).expect("decodes");
        assert_eq!((back.layers.len(), dropped), (1, 1));
    }

    #[test]
    fn preset_codes_round_trip_and_catch_typos() {
        let mut night = [0.0; N];
        night[2] = 0.6;
        night[5] = -1.0;
        night[13] = 1.0;
        let a = Preset { cat: "ARMO".into(), name: "Night Max".into(), vals: night };
        let b = Preset { cat: "ARMO".into(), name: "Day".into(), vals: [0.0; N] };
        let code = encode_presets("ARMO", &[&a, &b]);
        let back = decode_presets(&code).expect("decodes");
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].cat.as_str(), back[0].name.as_str(), back[0].vals), ("ARMO", "Night Max", night));
        assert_eq!(kind(&code), Some(Kind::Presets));
        assert!(decode_crosshair(&code).is_none(), "a preset code is not a crosshair");

        let typo = code.replacen(&code[5..6], if &code[5..6] == "a" { "b" } else { "a" }, 1);
        assert!(decode_presets(&typo).is_none(), "one wrong character is rejected");
        assert!(kind("hello world").is_none() && kind("").is_none());
    }
}
