//! Colours and interface prefs. Every surface is mixed from one base colour, like the 1.x CSS.

use gpui::{App, Global, Rgba, Rems, rems};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

pub const ACCENTS: &[(u32, &str)] = &[
    (0x7765ff, "Violet"), (0x3d7dff, "Blue"), (0x13a9c9, "Cyan"), (0x1fae63, "Green"),
    (0xe0860b, "Amber"), (0xe8457f, "Rose"), (0xe5484d, "Red"),
];

pub const BASES: &[(u32, &str)] = &[(0x101014, "Midnight"), (0x000000, "Black"), (0x0e131a, "Slate"), (0x17110c, "Warm"), (0xeeedf2, "Light")];

pub const PRESETS: &[(&str, u32, u32)] = &[
    ("Midnight", 0x101014, 0x7765ff), ("OLED", 0x000000, 0x7765ff), ("Slate", 0x0e131a, 0x3d7dff),
    ("Ocean", 0x08151a, 0x13a9c9), ("Forest", 0x0c140f, 0x1fae63), ("Ember", 0x17110c, 0xe0860b),
    ("Blossom", 0x170d13, 0xe8457f), ("Crimson", 0x150b0c, 0xe5484d), ("Paper", 0xeeedf2, 0x5b4be0),
];

/// Interface prefs saved in `%APPDATA%\Raven\ui.json` (the 1.x app kept these in the WebView).
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub accent: u32,
    pub base: u32,
    pub scale: f32,
    pub motion: bool,
    pub item: String,
    pub rail: bool,
    pub no_aside: bool,
    pub xh_bg: String,
    pub xh_zoom: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            accent: 0x7765ff, base: 0x101014, scale: 1.0, motion: true, item: "display".into(),
            rail: false, no_aside: false, xh_bg: "grid".into(), xh_zoom: 1,
        }
    }
}

impl Global for Prefs {}

fn path() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Raven").join("ui.json")
}

impl Prefs {
    pub fn load() -> Prefs {
        std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = std::fs::write(path(), serde_json::to_string_pretty(self).unwrap_or_default());
    }

    pub fn get(cx: &App) -> &Prefs {
        cx.global::<Prefs>()
    }

    /// Changes prefs, saves them and repaints every window.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut Prefs)) {
        let p = cx.global_mut::<Prefs>();
        f(p);
        p.save();
        let pal = Palette::new(p);
        cx.set_global(pal);
        cx.refresh_windows();
    }

    /// The backup file's "ui" block.
    pub fn to_backup(&self) -> Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    pub fn from_backup(v: &Value) -> Option<Prefs> {
        serde_json::from_value(v.clone()).ok()
    }
}

pub fn rgb(hex: u32) -> Rgba {
    gpui::rgb(hex)
}

/// `color-mix(in srgb, a, b t)`: t = 0 gives a, 1 gives b.
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

pub fn alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a: c.a * a, ..c }
}

pub fn is_light(hex: u32) -> bool {
    let (r, g, b) = ((hex >> 16) & 255, (hex >> 8) & 255, hex & 255);
    0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32 > 140.0
}

/// Resolved colours for the current prefs. Read with `Palette::get(cx)`.
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Rgba,
    pub side: Rgba,
    pub panel: Rgba,
    pub raise: Rgba,
    pub hover: Rgba,
    pub line: Rgba,
    pub row_hover: Rgba,
    pub btn_hover: Rgba,
    pub text: Rgba,
    pub soft: Rgba,
    pub dim: Rgba,
    pub mute: Rgba,
    pub acc: Rgba,
    pub acc2: Rgba,
    pub warn: Rgba,
    pub bad: Rgba,
    pub light: bool,
    pub motion: bool,
}

impl Global for Palette {}

impl Palette {
    pub fn new(p: &Prefs) -> Palette {
        let light = is_light(p.base);
        let base = rgb(p.base);
        let ink = if light { rgb(0x000000) } else { rgb(0xffffff) };
        let m = |t: f32| mix(base, ink, t);
        let acc = rgb(p.accent);
        Palette {
            bg: base,
            side: m(0.025),
            panel: m(0.04),
            raise: m(0.07),
            hover: m(0.095),
            line: m(0.11),
            row_hover: m(0.055),
            btn_hover: m(0.14),
            text: rgb(if light { 0x17161f } else { 0xecebf5 }),
            soft: rgb(if light { 0x45434f } else { 0xb9b7c9 }),
            dim: rgb(if light { 0x6c6a7a } else { 0x75738a }),
            mute: rgb(if light { 0x9b99a8 } else { 0x4b4a5c }),
            acc,
            acc2: if light { mix(acc, rgb(0x000000), 0.18) } else { mix(acc, rgb(0xffffff), 0.38) },
            warn: rgb(0xf0a03c),
            bad: rgb(0xff6b6b),
            light,
            motion: p.motion,
        }
    }

    pub fn get(cx: &App) -> Palette {
        *cx.global::<Palette>()
    }

    /// Accent at a given strength over transparent, like `color-mix(var(--acc) N%, transparent)`.
    pub fn acc_a(&self, a: f32) -> Rgba {
        alpha(self.acc, a)
    }
}

/// Design units: 1.x CSS pixels, scaled by the interface size setting (rem size = 16 px × scale).
pub fn u(px: f32) -> Rems {
    rems(px / 16.0)
}
