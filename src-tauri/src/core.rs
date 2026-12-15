use crate::share;
use crate::crosshair::{Saved, Xh};
use crate::gamma::{self, Vals, N};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::PathBuf;

pub struct Preset {
    pub cat: String,
    pub name: String,
    pub vals: Vals,
}

pub struct Core {
    pub vals: Vals,
    pub presets: Vec<Preset>,
    pub selected: i64,
    pub active: bool,
    pub ok: bool,
    pub status: String,
    pub dirty: bool,
    pub xh: Xh,
    pub saved: Vec<Saved>,
    pub hotkey_fails: Vec<String>,
    pub smooth_want: bool,
    pub smooth_on: bool,
    pub smooth_error: String,
    pub latency_want: bool,
    pub latency_on: bool,
    pub vibrance: bool,
    pub start_hidden: bool,
    pub roblox_seen: Option<String>,
    pub gpu: Option<String>,
}

fn dir() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Raven")
}

fn local() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default())
}

fn join(v: &Vals) -> String {
    v.iter()
        .map(|x| {
            let s = format!("{x:.2}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" || s.is_empty() { "0".to_string() } else { s.to_string() }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn bad_code(code: &str, wanted: &str) -> String {
    match share::kind(code) {
        Some(share::Kind::Crosshair) if wanted != "crosshair" => "That's a crosshair code. Import it under Crosshair → My crosshairs".into(),
        Some(share::Kind::Presets) if wanted != "preset" => "That's a preset code. Import it in the Display preset list".into(),
        _ => format!("That isn't a valid {wanted} code. Check for a typo"),
    }
}

const SHARE_PREFIX: &str = "raven1:";

/// One-line share code for presets: prefix + base64url of `cat|name|vals` lines.
pub fn encode(presets: &[&Preset]) -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    let body: Vec<String> = presets.iter().map(|p| format!("{}|{}|{}", p.cat, p.name, join(&p.vals))).collect();
    format!("{SHARE_PREFIX}{}", URL_SAFE_NO_PAD.encode(body.join("\n")))
}

/// Parses a share code from someone else, so every field is bounded and sanitised.
pub fn decode(code: &str) -> Option<Vec<Preset>> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    let body: String = code.trim().strip_prefix(SHARE_PREFIX)?.split_whitespace().collect();
    let text = String::from_utf8(URL_SAFE_NO_PAD.decode(body.trim_end_matches('=')).ok()?).ok()?;
    let clean = |s: &str, max: usize| s.chars().filter(|c| !c.is_control() && *c != '|').take(max).collect::<String>().trim().to_string();
    let out: Vec<Preset> = text
        .lines()
        .take(100)
        .filter_map(|line| {
            let f: Vec<&str> = line.splitn(3, '|').collect();
            let [cat, name, vals] = f[..] else { return None };
            let (cat, name) = (clean(cat, 30), clean(name, 40));
            let vals = split(vals).map(|x| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 });
            (!cat.is_empty() && !name.is_empty()).then_some(Preset { cat, name, vals })
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

fn split(s: &str) -> Vals {
    let mut v = [0.0; N];
    for (i, p) in s.split(',').take(N).enumerate() {
        v[i] = p.trim().parse().unwrap_or(0.0);
    }
    v
}

fn p(kv: &[(usize, f64)]) -> Vals {
    let mut v = [0.0; N];
    for &(i, x) in kv {
        v[i] = x;
    }
    v
}

impl Core {
    pub fn load() -> Core {
        let gpu = crate::nv::gpu();
        let mut c = Core {
            vals: [0.0; N], presets: vec![], selected: -1, active: true, ok: true, status: String::new(), dirty: false,
            xh: Xh::default(), saved: vec![], hotkey_fails: vec![], smooth_want: false, smooth_on: false,
            smooth_error: String::new(), latency_want: false, latency_on: false, start_hidden: false,
            vibrance: gpu.is_some() && crate::nv::vibrance_supported(), roblox_seen: None, gpu,
        };
        match fs::read_to_string(dir().join("settings.txt")) {
            Ok(text) => {
                for line in text.lines() {
                    let f: Vec<&str> = line.splitn(3, '|').collect();
                    if f.len() < 2 { continue; }
                    match f[0] {
                        "@active" => c.active = f[1] == "1",
                        "@current" => c.vals = split(f[1]),
                        "@selected" => c.selected = f[1].parse().unwrap_or(-1),
                        "@smooth" => c.smooth_want = f[1] == "1",
                        "@latency" => c.latency_want = f[1] == "1",
                        "@starthidden" => c.start_hidden = f[1] == "1",
                        "@xhair" => c.xh = serde_json::from_str(&f[1..].join("|")).unwrap_or_default(),
                        "@xhsaved" => c.saved = serde_json::from_str(&f[1..].join("|")).unwrap_or_default(),
                        _ if f.len() == 2 => c.presets.push(Preset { cat: "General".into(), name: f[0].into(), vals: split(f[1]) }),
                        _ => c.presets.push(Preset { cat: f[0].into(), name: f[1].into(), vals: split(f[2]) }),
                    }
                }
                if c.selected >= c.presets.len() as i64 { c.selected = -1; }
            }
            Err(_) => {
                let g = |n: &str, v: Vals| Preset { cat: "General".into(), name: n.into(), vals: v };
                c.presets = vec![
                    g("Default", [0.0; N]),
                    g("Dark Boost", p(&[(3, 0.5), (4, 0.7), (6, 0.3), (1, 0.1)])),
                    g("Dark Lift", p(&[(13, 0.75), (5, -0.25), (1, 0.1)])),
                    g("Pitch Black", p(&[(13, 1.0), (5, -0.3), (1, 0.15)])),
                    g("Bright", p(&[(0, 0.3), (3, 0.3), (2, 0.2)])),
                    g("Crisp", p(&[(1, 0.3), (4, 0.4), (5, -0.3)])),
                    g("Warm", p(&[(8, 0.4)])),
                    g("Cool", p(&[(8, -0.4)])),
                ];
                c.selected = 1;
                c.vals = c.presets[1].vals;
            }
        }
        c
    }

    pub fn save(&mut self) {
        let _ = fs::create_dir_all(dir());
        let mut lines = vec![
            format!("@active|{}", self.active as u8),
            format!("@current|{}", join(&self.vals)),
            format!("@selected|{}", self.selected),
            format!("@smooth|{}", self.smooth_want as u8),
            format!("@latency|{}", self.latency_want as u8),
            format!("@starthidden|{}", self.start_hidden as u8),
            format!("@xhair|{}", serde_json::to_string(&self.xh).unwrap_or_default()),
            format!("@xhsaved|{}", serde_json::to_string(&self.saved).unwrap_or_default()),
        ];
        lines.extend(self.presets.iter().map(|p| format!("{}|{}|{}", p.cat, p.name, join(&p.vals))));
        let _ = fs::write(dir().join("settings.txt"), lines.join("\r\n") + "\r\n");
        self.dirty = false;
    }

    pub fn apply(&mut self) {
        if self.vibrance { crate::nv::set_vibrance(if self.active { self.vals[14] } else { 0.0 }); }
        if !self.active {
            gamma::restore();
            self.status = "Inactive".into();
            self.ok = true;
            return;
        }
        let (n, total) = gamma::apply(&self.vals);
        self.ok = n == total;
        self.status = if self.ok { format!("Active · {n} {}", if n == 1 { "display" } else { "displays" }) } else { "Windows blocked this curve. Unlock full range or tone it down".into() };
    }

    pub fn set_active(&mut self, on: bool) {
        self.active = on;
        self.dirty = true;
        self.apply();
    }

    pub fn select(&mut self, i: i64) {
        let Some(p) = usize::try_from(i).ok().and_then(|i| self.presets.get(i)) else { return };
        self.vals = p.vals;
        self.selected = i;
        self.dirty = true;
        self.apply();
    }

    fn current_cat(&self) -> String {
        usize::try_from(self.selected).ok().and_then(|i| self.presets.get(i)).or(self.presets.first()).map_or("General".into(), |p| p.cat.clone())
    }

    fn cats(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for p in &self.presets {
            if !out.contains(&p.cat) { out.push(p.cat.clone()); }
        }
        out
    }

    pub fn select_in_cat(&mut self, n: usize) {
        let cat = self.current_cat();
        let idx: Vec<usize> = (0..self.presets.len()).filter(|&i| self.presets[i].cat == cat).collect();
        if let Some(&i) = idx.get(n) { self.select(i as i64); }
    }

    pub fn cycle_cat(&mut self, dir: i64) {
        let cats = self.cats();
        if cats.is_empty() { return; }
        let at = cats.iter().position(|c| *c == self.current_cat()).unwrap_or(0) as i64;
        let next = &cats[((at + dir).rem_euclid(cats.len() as i64)) as usize];
        if let Some(i) = self.presets.iter().position(|p| p.cat == *next) { self.select(i as i64); }
    }

    pub fn nudge_gamma(&mut self, d: f64) {
        self.vals[3] = ((self.vals[3] + d).clamp(-1.0, 1.0) * 100.0).round() / 100.0;
        self.dirty = true;
        if self.active { self.apply() } else { self.set_active(true) }
    }

    fn set_xh_field(&mut self, k: &str, v: &Value) {
        let mut obj = serde_json::to_value(&self.xh).unwrap_or_default();
        if let Some(m) = obj.as_object_mut() {
            if m.contains_key(k) { m.insert(k.into(), v.clone()); }
        }
        if let Ok(x) = serde_json::from_value(obj) { self.xh = x; }
        if k == "pos" && self.xh.pos == "custom" && self.xh.x < 0.0 {
            let (w, h) = crate::win::screen_size();
            self.xh.x = (w / 2) as f64;
            self.xh.y = (h / 2) as f64;
        }
    }

    fn load_shape(&mut self, src: &Xh) {
        let keep = self.xh.clone();
        self.xh = Xh { on: true, pos: keep.pos, off_x: keep.off_x, off_y: keep.off_y, x: keep.x, y: keep.y, ..src.clone() };
    }

    pub fn crosshair_center(&self) -> (i32, i32) {
        let (w, h) = crate::win::screen_size();
        if self.xh.pos == "custom" { (self.xh.x as i32, self.xh.y as i32) } else { (w / 2, h / 2) }
    }

    /// Replaces the preset with the same game and name, or adds it at the end of its game group.
    fn upsert(&mut self, p: Preset) -> usize {
        if let Some(at) = self.presets.iter().position(|x| x.cat == p.cat && x.name == p.name) {
            self.presets[at].vals = p.vals;
            return at;
        }
        let at = self.presets.iter().rposition(|x| x.cat == p.cat).map_or(self.presets.len(), |x| x + 1);
        if self.selected >= at as i64 { self.selected += 1; }
        self.presets.insert(at, p);
        at
    }

    pub fn export(&self, cat: &str) -> String {
        share::encode_presets(cat, &self.presets.iter().filter(|p| p.cat == cat).collect::<Vec<_>>())
    }

    /// Returns how many presets were added or replaced. Also accepts the older `raven1:` codes.
    pub fn import(&mut self, code: &str) -> Result<usize, String> {
        let presets = share::decode_presets(code).or_else(|| decode(code)).ok_or_else(|| bad_code(code, "preset"))?;
        let n = presets.len();
        for p in presets { self.upsert(p); }
        self.save();
        Ok(n)
    }

    /// Code for a saved crosshair, or the current one when `index` is None.
    pub fn export_xh(&self, index: Option<usize>) -> String {
        share::encode_crosshair(index.and_then(|i| self.saved.get(i)).map_or(&self.xh, |s| &s.cfg))
    }

    /// Adds the shared crosshair to My crosshairs, replacing one with the same name.
    pub fn import_xh(&mut self, code: &str, name: &str) -> Result<(), String> {
        let cfg = share::decode_crosshair(code).ok_or_else(|| bad_code(code, "crosshair"))?;
        let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_string();
        let name = if name.is_empty() { "Shared crosshair".to_string() } else { name };
        match self.saved.iter_mut().find(|s| s.name == name) {
            Some(s) => s.cfg = cfg,
            None => self.saved.push(Saved { name, cfg }),
        }
        self.save();
        Ok(())
    }

    pub fn smooth_capable(&self) -> bool {
        self.gpu.as_deref().is_some_and(crate::nv::capable)
    }

    pub fn state(&self) -> Value {
        let curve: Vec<Vec<f64>> = (0..3).map(|ch| (0..=64).map(|i| (gamma::map(i as f64 / 64.0, &self.vals, ch) * 1e4).round() / 1e4).collect()).collect();
        let modified = usize::try_from(self.selected).ok().and_then(|i| self.presets.get(i)).is_some_and(|p| p.vals != self.vals);
        let (w, h) = crate::win::screen_size();
        let capable = self.smooth_capable();
        let note = if !capable {
            format!("Needs an NVIDIA RTX 40 or 50 series GPU{}.", self.gpu.as_ref().map_or(String::new(), |g| format!(" (found {g})")))
        } else if !self.smooth_error.is_empty() {
            self.smooth_error.clone()
        } else {
            "Driver frame generation for Roblox only. Restart Roblox to apply.".into()
        };
        json!({
            "active": self.active, "ok": self.ok, "status": self.status, "vals": self.vals, "selected": self.selected,
            "modified": modified, "curve": curve,
            "presets": self.presets.iter().map(|p| json!({"cat": p.cat, "name": p.name})).collect::<Vec<_>>(),
            "xh": self.xh, "xhPreview": crate::crosshair::png_data_url(&self.xh), "xhSaved": self.saved,
            "gammaUnlocked": gamma::unlocked(), "hotkeyFails": self.hotkey_fails, "flags": flags(),
            "smooth": {"capable": capable, "on": self.smooth_on, "note": note, "error": !self.smooth_error.is_empty(),
                       "exe": self.roblox_seen.clone().unwrap_or_else(latest_roblox)},
            "latency": {"capable": self.gpu.is_some(), "on": self.latency_on},
            "vibrance": self.vibrance,
            "autostart": autostart(), "startHidden": self.start_hidden,
            "screen": {"w": w, "h": h},
        })
    }

    /// Handles a UI command. Returns true if the crosshair overlay needs redrawing.
    pub fn api(&mut self, d: &Value) -> bool {
        let s = |k: &str| d[k].as_str().unwrap_or("").replace('|', "").trim().to_string();
        let i = |k: &str| d[k].as_i64().unwrap_or(-1);
        match d["cmd"].as_str().unwrap_or("") {
            "set" => {
                if let Some(v) = usize::try_from(i("i")).ok().filter(|&n| n < N) {
                    self.vals[v] = d["v"].as_f64().unwrap_or(0.0).clamp(-1.0, 1.0);
                }
                self.dirty = true;
                self.apply();
            }
            "reset" => {
                for k in d["idx"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                    if (k as usize) < N { self.vals[k as usize] = 0.0; }
                }
                self.dirty = true;
                self.apply();
            }
            "active" => self.set_active(d["on"].as_bool().unwrap_or(false)),
            "select" => self.select(i("index")),
            "save" => {
                let name = s("name");
                if name.is_empty() { return false; }
                let cat = Some(s("cat")).filter(|c| !c.is_empty()).unwrap_or("General".into());
                let vals = self.vals;
                self.selected = self.upsert(Preset { cat, name, vals }) as i64;
                self.save();
            }
            "delete" => {
                if let Some(del) = usize::try_from(i("index")).ok().filter(|&n| n < self.presets.len()) {
                    self.presets.remove(del);
                    self.selected = -1;
                    self.save();
                }
            }
            "xh" => {
                self.set_xh_field(&s("k"), &d["v"]);
                self.dirty = true;
                return true;
            }
            "xhset" => {
                for (k, v) in d["v"].as_object().into_iter().flatten() { self.set_xh_field(k, v); }
                self.dirty = true;
                return true;
            }
            "xhsave" => {
                let name = s("name");
                if name.is_empty() { return false; }
                let entry = Saved { name: name.clone(), cfg: self.xh.clone() };
                match self.saved.iter().position(|x| x.name == name) {
                    Some(at) => self.saved[at] = entry,
                    None => self.saved.push(entry),
                }
                self.save();
            }
            "xhdel" => {
                if let Some(at) = usize::try_from(i("index")).ok().filter(|&n| n < self.saved.len()) {
                    self.saved.remove(at);
                    self.save();
                }
            }
            "xhload" => {
                if let Some(x) = usize::try_from(i("index")).ok().and_then(|n| self.saved.get(n)).map(|x| x.cfg.clone()) {
                    self.load_shape(&x);
                    self.dirty = true;
                    return true;
                }
            }
            "flag" => set_flag(&s("id"), d["on"].as_bool().unwrap_or(false)),
            "autostart" => set_autostart(d["on"].as_bool().unwrap_or(false)),
            "starthidden" => { self.start_hidden = d["on"].as_bool().unwrap_or(false); self.save(); }
            _ => {}
        }
        false
    }
}

// ---------- Roblox FastFlags (Bloxstrap/Corestrap ClientAppSettings.json) ----------

const FLAG_SETS: &[(&str, &str, &str, &[(&str, &str)])] = &[
    ("vulkan", "Vulkan renderer", "Needed for NVIDIA Smooth Motion. Turn off for DirectX 11, which Ultra Low Latency needs.", &[("FFlagDebugGraphicsPreferVulkan", "True"), ("FFlagDebugGraphicsPreferD3D11", "False"), ("FFlagDebugGraphicsPreferOpenGL", "False"), ("FFlagHandleAltEnterFullscreenManually", "False")]),
    ("dpi", "Disable DPI scaling", "Render at full resolution, sharper on high-DPI screens.", &[("DFFlagDisableDPIScale", "True")]),
    ("grass", "Remove grass", "No terrain grass, so prone players can't hide in it.", &[("FIntFRMMinGrassDistance", "0"), ("FIntFRMMaxGrassDistance", "0"), ("FIntGrassMovementReducedMotionFactor", "0")]),
    ("tex", "Low textures", "Flat textures make players stand out. More FPS.", &[("DFFlagTextureQualityOverrideEnabled", "True"), ("DFIntTextureQualityOverride", "0")]),
    ("msaa", "No anti-aliasing", "Sharper distant edges. More FPS.", &[("FIntDebugForceMSAASamples", "0")]),
    ("csg", "Low detail unions", "Low-detail CSG parts at all distances. More FPS on big maps.", &[("DFIntCSGLevelOfDetailSwitchingDistance", "0"), ("DFIntCSGLevelOfDetailSwitchingDistanceL12", "0"), ("DFIntCSGLevelOfDetailSwitchingDistanceL23", "0"), ("DFIntCSGLevelOfDetailSwitchingDistanceL34", "0")]),
    ("quality", "Force lowest quality", "Lowest graphics level, less fog and shadows. Max FPS.", &[("DFIntDebugFRMQualityLevelOverride", "1")]),
    ("voxel", "Pause voxel lighting", "Freezes voxel light and shadow updates. Effect varies by game.", &[("DFFlagDebugPauseVoxelizer", "True")]),
    ("sky", "Gray sky", "Replaces the skybox with flat gray.", &[("FFlagDebugSkyGray", "True")]),
];

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn run_command() -> String {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    format!("\"{exe}\" --autostart")
}

pub fn autostart() -> bool {
    crate::win::reg_string(crate::win::HKCU, RUN_KEY, "Raven").is_some()
}

pub fn set_autostart(on: bool) {
    use crate::win::{delete_reg_value, set_reg_string, HKCU};
    if on { set_reg_string(HKCU, RUN_KEY, "Raven", &run_command()); } else { delete_reg_value(HKCU, RUN_KEY, "Raven"); }
}

/// Keeps the startup entry pointing at this copy of Raven if it was moved or reinstalled.
pub fn repair_autostart() {
    if crate::win::reg_string(crate::win::HKCU, RUN_KEY, "Raven").is_some_and(|v| v != run_command()) { set_autostart(true); }
}

fn flag_file() -> PathBuf {
    local().join(r"Bloxstrap\Modifications\ClientSettings\ClientAppSettings.json")
}

fn read_flags() -> Map<String, Value> {
    fs::read_to_string(flag_file()).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}

fn as_text(v: &Value) -> String {
    v.as_str().map(String::from).unwrap_or_else(|| v.to_string())
}

fn flags() -> Value {
    let cur = read_flags();
    FLAG_SETS
        .iter()
        .map(|(id, name, desc, kv)| {
            let on = kv.iter().all(|(k, v)| cur.get(*k).is_some_and(|x| as_text(x) == *v));
            json!({"id": id, "name": name, "desc": desc, "on": on})
        })
        .collect()
}

fn set_flag(id: &str, on: bool) {
    let Some((_, _, _, kv)) = FLAG_SETS.iter().find(|f| f.0 == id) else { return };
    let mut cur = read_flags();
    for (k, v) in kv.iter() {
        if on { cur.insert(k.to_string(), Value::String(v.to_string())); } else { cur.remove(*k); }
    }
    let path = flag_file();
    if let Some(p) = path.parent() { let _ = fs::create_dir_all(p); }
    let _ = fs::write(path, serde_json::to_string_pretty(&cur).unwrap_or_default());
}

// ---------- Roblox install detection ----------

pub fn versions_dirs() -> Vec<PathBuf> {
    fs::read_dir(local()).into_iter().flatten().flatten().map(|e| e.path().join("Versions")).filter(|p| p.is_dir()).collect()
}

/// Newest RobloxPlayerBeta.exe across every bootstrapper's Versions folder.
pub fn latest_roblox() -> String {
    versions_dirs()
        .iter()
        .flat_map(|v| fs::read_dir(v).into_iter().flatten().flatten())
        .filter_map(|e| {
            let exe = e.path().join("RobloxPlayerBeta.exe");
            let t = e.metadata().and_then(|m| m.created()).ok()?;
            exe.is_file().then_some((t, exe))
        })
        .max_by_key(|(t, _)| *t)
        .map_or("robloxplayerbeta.exe".into(), |(_, exe)| exe.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_codes_round_trip_and_reject_junk() {
        let a = Preset { cat: "ARMO".into(), name: "Night Max".into(), vals: p(&[(2, 0.6), (5, -1.0), (13, 1.0), (14, 0.4)]) };
        let b = Preset { cat: "ARMO".into(), name: "Day".into(), vals: p(&[(1, 0.1)]) };
        let code = encode(&[&a, &b]);
        assert!(!code.contains(['\n', ' ', '+', '/', '=']));
        let back = decode(&format!("  {}\n{} ", &code[..20], &code[20..])).expect("wrapped code still decodes");
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].cat.as_str(), back[0].name.as_str(), back[0].vals), ("ARMO", "Night Max", a.vals));

        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
        let evil = format!("{SHARE_PREFIX}{}", URL_SAFE_NO_PAD.encode("G|x|NaN,9,-9\n|empty|0\nno fields"));
        let v = decode(&evil).expect("one valid line");
        assert_eq!(v.len(), 1);
        assert_eq!(&v[0].vals[..3], &[0.0, 1.0, -1.0]);
        assert!(decode("hello").is_none() && decode("raven1:!!!").is_none());
    }

    #[test]
    fn number_format_matches_legacy() {
        let mut v = [0.0; N];
        v[0] = 0.25;
        v[1] = -1.0;
        v[2] = 0.1;
        v[3] = -0.0001;
        assert!(join(&v).starts_with("0.25,-1,0.1,0,"));
        assert_eq!(split("0.25,-1"), {
            let mut x = [0.0; N];
            x[0] = 0.25;
            x[1] = -1.0;
            x
        });
    }
}

// ---------- backup ----------

pub fn backup(ui: Value) -> Value {
    let on: Vec<Value> = flags().as_array().into_iter().flatten().filter(|f| f["on"] == true).map(|f| f["id"].clone()).collect();
    json!({"raven": "backup", "version": 1, "settings": fs::read_to_string(dir().join("settings.txt")).unwrap_or_default(), "flags": on, "ui": ui})
}

/// Writes the backup's settings and flags back to disk. Returns its ui block.
pub fn restore(text: &str) -> Result<Value, String> {
    let b: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "That file isn't a Raven backup".to_string())?;
    let settings = b["settings"].as_str().filter(|_| b["raven"] == "backup").ok_or("That file isn't a Raven backup")?;
    let _ = fs::create_dir_all(dir());
    fs::write(dir().join("settings.txt"), settings).map_err(|e| format!("Couldn't write settings: {e}"))?;
    let want: Vec<&str> = b["flags"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
    for (id, ..) in FLAG_SETS { set_flag(id, want.contains(id)); }
    Ok(b["ui"].clone())
}
