//! Short share codes like `abbf-0252-gwq4-153f`: a compact binary record, a CRC-8 to catch typos,
//! then Crockford base32 in groups of four. The first byte says what the code holds.

use crate::core::Preset;
use crate::crosshair::Xh;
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

// ---------- crosshair: shape and colours only; position and on/off stay with each person ----------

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

pub fn encode_crosshair(x: &Xh) -> String {
    let flags = [x.smooth, x.lines, x.top, x.bottom, x.left, x.right, x.dot, x.dot_square, x.circle, x.outline]
        .iter()
        .enumerate()
        .fold(0u16, |f, (i, &on)| if on { f | 1 << i } else { f });
    let mut b = vec![CROSSHAIR];
    b.extend_from_slice(&flags.to_le_bytes());
    b.extend_from_slice(&rgb(&x.color));
    b.extend([byte(x.opacity, 100.0), byte(x.length, 1.0), byte(x.thickness, 1.0), byte(x.gap, 1.0), byte(x.rotation, 1.0)]);
    b.extend([byte(x.dot_size, 1.0), byte(x.radius, 1.0), byte(x.circle_thickness, 2.0), byte(x.outline_width, 1.0)]);
    b.extend_from_slice(&rgb(&x.outline_color));
    b.push(byte(x.outline_opacity, 100.0));
    to_code(b)
}

pub fn decode_crosshair(code: &str) -> Option<Xh> {
    let bytes = from_code(code)?;
    let mut r = Reader(&bytes);
    if r.u8()? != CROSSHAIR { return None; }
    let f = u16::from_le_bytes([r.u8()?, r.u8()?]);
    let on = |i: u16| f & (1 << i) != 0;
    let mut n = || r.u8().map(|v| v as f64);
    let color = hex([n()? as u8, n()? as u8, n()? as u8]);
    let opacity = (n()? / 100.0).clamp(0.0, 1.0);
    let (length, thickness, gap, rotation) = (n()?.min(60.0), n()?.clamp(1.0, 12.0), n()?.min(40.0), n()?.min(90.0));
    let (dot_size, radius, circle_thickness, outline_width) = (n()?.clamp(1.0, 16.0), n()?.clamp(2.0, 80.0), (n()? / 2.0).clamp(1.0, 10.0), n()?.clamp(1.0, 4.0));
    let outline_color = hex([n()? as u8, n()? as u8, n()? as u8]);
    let outline_opacity = (n()? / 100.0).clamp(0.0, 1.0);
    Some(Xh {
        color, opacity, smooth: on(0), lines: on(1), length, thickness, gap, rotation,
        top: on(2), bottom: on(3), left: on(4), right: on(5),
        dot: on(6), dot_size, dot_square: on(7), circle: on(8), radius, circle_thickness,
        outline: on(9), outline_width, outline_color, outline_opacity,
        ..Xh::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crosshair_code_is_eight_groups_and_round_trips() {
        let x = Xh { color: "#2fe6e6".into(), circle: true, circle_thickness: 1.5, opacity: 0.55, rotation: 45.0, dot: true, ..Xh::default() };
        let code = encode_crosshair(&x);
        assert_eq!(code.len(), 39, "{code}");
        assert_eq!(code.split('-').count(), 8);
        let back = decode_crosshair(&code.to_uppercase().replace('-', " ")).expect("decodes");
        assert_eq!(encode_crosshair(&back), code);
        assert_eq!((back.color.as_str(), back.circle_thickness, back.opacity, back.rotation), ("#2fe6e6", 1.5, 0.55, 45.0));
        assert_eq!(kind(&code), Some(Kind::Crosshair));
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
