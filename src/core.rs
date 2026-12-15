use crate::share;
use crate::crosshair::{self, History, Kind, Layer, Saved, Xh, MAX_LAYERS};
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
    pub xh_history: History,
    /// Why the last crosshair command failed. Cleared by the next one.
    pub xh_error: String,
    pub saved: Vec<Saved>,
    pub hotkey_fails: Vec<String>,
    pub smooth_want: bool,
    pub smooth_on: bool,
    pub smooth_error: String,
    pub latency_want: bool,
    pub latency_on: bool,
    pub vibrance: bool,
    pub start_hidden: bool,
    pub keep_running: bool,
    pub hide_capture: bool,
    pub toast: bool,
    pub fade: bool,
    pub roblox_seen: Option<String>,
    pub gpu: Option<String>,
}

fn now_ms() -> u64 {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed().as_millis() as u64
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
            xh: Xh::default(), xh_history: History::default(), xh_error: String::new(), saved: vec![], hotkey_fails: vec![], smooth_want: false, smooth_on: false,
            smooth_error: String::new(), latency_want: false, latency_on: false, start_hidden: false, keep_running: false, hide_capture: true, toast: true, fade: true,
            vibrance: gpu.is_some() && crate::nv::vibrance_supported(), roblox_seen: None, gpu,
        };
        match fs::read_to_string(dir().join("settings.txt")) {
            Ok(text) => {
                let mut raw = 0i64;
                let mut gone: Vec<i64> = vec![];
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
                        "@keeprunning" => c.keep_running = f[1] == "1",
                        "@hidecapture" => { c.hide_capture = f[1] != "0"; crate::crosshair::HIDE_CAPTURE.store(c.hide_capture, std::sync::atomic::Ordering::Relaxed); }
                        "@fade" => c.fade = f[1] != "0",
                        "@toast" => c.toast = f[1] != "0",
                        "@xhair" => c.xh = serde_json::from_str(&f[1..].join("|")).unwrap_or_default(), // reads the 1.x flat format too
                        "@xhsaved" => c.saved = serde_json::from_str(&f[1..].join("|")).unwrap_or_default(),
                        _ => {
                            let (cat, name, vals) = if f.len() == 2 { ("General", f[0], f[1]) } else { (f[0], f[1], f[2]) };
                            if name.starts_with('@') { gone.push(raw); } else { c.presets.push(Preset { cat: cat.into(), name: name.into(), vals: split(vals) }); }
                            raw += 1;
                        }
                    }
                }
                if gone.contains(&c.selected) { c.selected = -1; } else { c.selected -= gone.iter().filter(|&&g| g < c.selected).count() as i64; }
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
            format!("@keeprunning|{}", self.keep_running as u8),
            format!("@hidecapture|{}", self.hide_capture as u8),
            format!("@toast|{}", self.toast as u8),
            format!("@fade|{}", self.fade as u8),
            format!("@xhair|{}", serde_json::to_string(&self.xh).unwrap_or_default()),
            format!("@xhsaved|{}", serde_json::to_string(&self.saved).unwrap_or_default()),
        ];
        lines.extend(self.presets.iter().map(|p| format!("{}|{}|{}", p.cat, p.name, join(&p.vals))));
        let _ = fs::write(dir().join("settings.txt"), lines.join("\r\n") + "\r\n");
        self.dirty = false;
    }

    pub fn apply(&mut self) {
        if crate::backend::HOLD.load(std::sync::atomic::Ordering::Relaxed) { return; }
        if self.vibrance { crate::nv::set_vibrance(if self.active { self.vals[14] } else { 0.0 }); }
        if !self.active {
            gamma::restore();
            self.status = "Inactive".into();
            self.ok = true;
            return;
        }
        let (n, total) = gamma::apply(&self.vals);
        self.ok = n == total;
        self.status = if self.ok { format!("Active · {n} {}", if n == 1 { "display" } else { "displays" }) } else if gamma::unlocked() { "Windows still blocks this curve. Restart your PC to finish unlocking".into() } else { "Windows blocked this curve. Unlock full range below, or tone it down".into() };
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

    /// Crosshair level fields. Position and on/off are not undoable; smooth is.
    fn set_xh_field(&mut self, k: &str, v: &Value) {
        let (num, text, flag) = (v.as_f64().filter(|n| n.is_finite()), v.as_str(), v.as_bool());
        match k {
            "on" => if let Some(b) = flag { self.xh.on = b },
            "smooth" => if let Some(b) = flag { self.edit(None, |x| { x.smooth = b; Ok(()) }) },
            "pos" => if let Some(t) = text {
                self.xh.pos = if t == "custom" { "custom".into() } else { "center".into() };
                if self.xh.pos == "custom" && self.xh.x < 0.0 {
                    let (w, h) = crate::win::screen_size();
                    self.xh.x = (w / 2) as f64;
                    self.xh.y = (h / 2) as f64;
                }
            },
            "offX" => if let Some(n) = num { self.xh.off_x = n },
            "offY" => if let Some(n) = num { self.xh.off_y = n },
            "x" => if let Some(n) = num { self.xh.x = n },
            "y" => if let Some(n) = num { self.xh.y = n },
            _ => {}
        }
    }

    /// Runs a crosshair edit and records it for undo when it changed the design. `key` names the field being
    /// dragged so a burst of edits to it becomes one step. An error leaves the crosshair untouched.
    fn edit(&mut self, key: Option<(u32, String)>, f: impl FnOnce(&mut Xh) -> Result<(), String>) {
        let before = self.xh.clone();
        match f(&mut self.xh) {
            Err(e) => { self.xh = before; self.xh_error = e; }
            Ok(()) => {
                if !before.design_eq(&self.xh) { self.xh_history.record(before, key, now_ms()); }
                self.dirty = true;
            }
        }
    }

    /// Replaces the shape with a saved or library one, keeping this person's position. One undo step.
    fn load_shape(&mut self, src: &Xh) {
        let src = src.clone();
        self.edit(None, |x| { x.set_design(&src); x.on = true; Ok(()) });
    }

    fn undo_redo(&mut self, undo: bool) {
        let h = &mut self.xh_history;
        let to = if undo { h.undo(&self.xh) } else { h.redo(&self.xh) };
        if let Some(to) = to { self.xh.set_design(&to); self.dirty = true; }
    }

    fn xlayer(&mut self, d: &Value) {
        let id = d["id"].as_u64().unwrap_or(0) as u32;
        let key = d["k"].as_str().unwrap_or("").to_string();
        let missing = |x: &Xh| x.layer(id).is_none().then(|| "That layer no longer exists".to_string());
        match d["op"].as_str().unwrap_or("") {
            "add" => {
                let kind = Kind::parse(d["kind"].as_str().unwrap_or("")).unwrap_or(Kind::Lines);
                let at = d["index"].as_u64().map(|n| n as usize);
                self.edit(None, |x| {
                    if x.layers.len() >= MAX_LAYERS { return Err(format!("A crosshair can have up to {MAX_LAYERS} layers")); }
                    let mut l = Layer::new(kind, x.next_id(), x.layers.last().map_or("", |l| l.color.as_str()));
                    l.name = x.fresh_name(&l.name);
                    let at = at.map_or(x.layers.len(), |n| n.min(x.layers.len()));
                    x.layers.insert(at, l);
                    Ok(())
                });
            }
            "set" => {
                let v = d["v"].clone();
                self.edit(Some((id, key.clone())), |x| {
                    if let Some(e) = missing(x) { return Err(e); }
                    if key == "name" {
                        let n = crosshair::clean_name(v.as_str().unwrap_or(""), 40);
                        if n.is_empty() { return Err("A layer needs a name".into()); }
                    }
                    x.layers.iter_mut().find(|l| l.id == id).map_or(Ok(()), |l| l.set(&key, &v))
                });
            }
            "rename" => {
                let name = d["name"].clone();
                self.edit(None, |x| {
                    if let Some(e) = missing(x) { return Err(e); }
                    let n = crosshair::clean_name(name.as_str().unwrap_or(""), 40);
                    if n.is_empty() { return Err("A layer needs a name".into()); }
                    x.layers.iter_mut().find(|l| l.id == id).map_or(Ok(()), |l| l.set("name", &Value::String(n)))
                });
            }
            "remove" => self.edit(None, |x| {
                if let Some(e) = missing(x) { return Err(e); }
                if x.layers.len() == 1 { return Err("A crosshair needs at least one layer".into()); }
                x.layers.retain(|l| l.id != id);
                Ok(())
            }),
            "duplicate" => self.edit(None, |x| {
                if let Some(e) = missing(x) { return Err(e); }
                if x.layers.len() >= MAX_LAYERS { return Err(format!("A crosshair can have up to {MAX_LAYERS} layers")); }
                let at = x.layers.iter().position(|l| l.id == id).unwrap_or(0);
                let mut l = x.layers[at].clone();
                l.id = x.next_id();
                l.name = x.fresh_name(&crosshair::clean_name(&format!("{} copy", l.name), 40));
                x.layers.insert(at + 1, l);
                Ok(())
            }),
            "move" => {
                let to = d["to"].as_u64().unwrap_or(0) as usize;
                self.edit(None, |x| {
                    if let Some(e) = missing(x) { return Err(e); }
                    let from = x.layers.iter().position(|l| l.id == id).unwrap_or(0);
                    let l = x.layers.remove(from);
                    x.layers.insert(to.min(x.layers.len()), l);
                    Ok(())
                });
            }
            "image" => {
                let path = d["path"].as_str().unwrap_or("").to_string();
                match crosshair::load_pic(&path) {
                    Err(e) => self.xh_error = e,
                    Ok(pic) => self.edit(None, |x| {
                        let Some(l) = x.layers.iter_mut().find(|l| l.id == id) else { return Err("That layer no longer exists".into()) };
                        if l.kind != Kind::Image { return Err("Only image layers hold a picture".into()); }
                        l.img = Some(pic);
                        Ok(())
                    }),
                }
            }
            _ => {}
        }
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

    /// Returns how many presets were added or replaced.
    pub fn import(&mut self, code: &str) -> Result<usize, String> {
        let presets = share::decode_presets(code).ok_or_else(|| bad_code(code, "preset"))?;
        let n = presets.len();
        for p in presets { self.upsert(p); }
        self.save();
        Ok(n)
    }

    /// Code for a saved crosshair, or for the current one with `name` (empty for none).
    pub fn export_xh(&self, index: Option<usize>, name: &str) -> String {
        match index.and_then(|i| self.saved.get(i)) {
            Some(s) => share::encode_crosshair(&s.cfg, &s.name),
            None => share::encode_crosshair(&self.xh, name),
        }
    }

    /// Adds the shared crosshair to My crosshairs under the name in the code, replacing one with the same name.
    /// Returns that name.
    #[allow(dead_code)] // kept for callers that don't need the image count
    pub fn import_xh(&mut self, code: &str) -> Result<String, String> {
        self.import_xh_ex(code).map(|(name, _)| name)
    }

    /// Like `import_xh`, also returning how many image layers the sender had that a code can't carry.
    pub fn import_xh_ex(&mut self, code: &str) -> Result<(String, usize), String> {
        let (cfg, name, dropped) = share::decode_crosshair(code).ok_or_else(|| bad_code(code, "crosshair"))?;
        let name: String = name.unwrap_or_default().chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_string();
        let name = if name.is_empty() { "Shared crosshair".to_string() } else { name };
        match self.saved.iter_mut().find(|s| s.name == name) {
            Some(s) => s.cfg = cfg,
            None => self.saved.push(Saved { name: name.clone(), cfg }),
        }
        self.save();
        Ok((name, dropped))
    }

    pub fn smooth_capable(&self) -> bool {
        self.gpu.as_deref().is_some_and(crate::nv::capable)
    }

    fn xh_state(&self) -> Value {
        let mut v = self.xh.ui();
        if let Some(o) = v.as_object_mut() {
            o.insert("canUndo".into(), self.xh_history.can_undo().into());
            o.insert("canRedo".into(), self.xh_history.can_redo().into());
            o.insert("error".into(), self.xh_error.clone().into());
        }
        v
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
            "xh": self.xh_state(), "xhSaved": self.saved,
            "gammaUnlocked": gamma::unlocked(), "hotkeyFails": self.hotkey_fails, "flags": flags(),
            "smooth": {"capable": capable, "on": self.smooth_on, "note": note, "error": !self.smooth_error.is_empty(),
                       "exe": self.roblox_seen.clone().unwrap_or_else(latest_roblox)},
            "latency": {"capable": self.gpu.is_some(), "on": self.latency_on},
            "vibrance": self.vibrance, "hdr": crate::win::hdr_cached(),
            "autostart": autostart(), "startHidden": self.start_hidden, "keepRunning": self.keep_running, "hideCapture": self.hide_capture, "toast": self.toast, "fade": self.fade,
            "screen": {"w": w, "h": h},
        })
    }

    /// Handles a UI command. Returns true if the crosshair overlay needs redrawing.
    pub fn api(&mut self, d: &Value) -> bool {
        let s = |k: &str| d[k].as_str().unwrap_or("").replace('|', "").trim().to_string();
        let i = |k: &str| d[k].as_i64().unwrap_or(-1);
        if d["cmd"].as_str().is_some_and(|c| c.starts_with('x')) { self.xh_error.clear(); }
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
            "select" => { self.select(i("index")); if !self.active { self.set_active(true) } }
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
                // Position and on/off apply directly; the rest is a whole shape (layers, or the 1.x flat fields) and one undo step.
                let mut shape = serde_json::Map::new();
                for (k, v) in d["v"].as_object().into_iter().flatten() {
                    if matches!(k.as_str(), "on" | "pos" | "offX" | "offY" | "x" | "y") { self.set_xh_field(k, v); } else { shape.insert(k.clone(), v.clone()); }
                }
                if !shape.is_empty() {
                    let x = Xh::from_json(&Value::Object(shape));
                    self.edit(None, |cur| { cur.set_design(&x); Ok(()) });
                }
                self.dirty = true;
                return true;
            }
            "xlayer" => {
                self.xlayer(d);
                return true;
            }
            "xundo" | "xredo" => {
                self.undo_redo(d["cmd"] == "xundo");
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
            "keeprunning" => { self.keep_running = d["on"].as_bool().unwrap_or(false); self.save(); }
            "toast" => { self.toast = d["on"].as_bool().unwrap_or(true); self.save(); return true; }
            "hidecapture" => { self.hide_capture = d["on"].as_bool().unwrap_or(true); crate::crosshair::HIDE_CAPTURE.store(self.hide_capture, std::sync::atomic::Ordering::Relaxed); self.save(); return true; }
            "fade" => { self.fade = d["on"].as_bool().unwrap_or(true); self.save(); }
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

    fn blank() -> Core {
        let mut c = Core::load();
        c.xh = Xh::default();
        c.xh_history = History::default();
        c
    }

    #[test]
    fn layer_commands_and_undo() {
        let mut c = blank();
        let go = |c: &mut Core, v: Value| assert!(c.api(&v));
        go(&mut c, json!({"cmd": "xlayer", "op": "add", "kind": "circle"}));
        go(&mut c, json!({"cmd": "xlayer", "op": "add", "kind": "dot", "index": 0}));
        let ids: Vec<u32> = c.xh.layers.iter().map(|l| l.id).collect();
        assert_eq!(ids, [3, 1, 2]);
        assert_eq!(c.xh.layers[2].color, "#39ff88", "new layers take the top colour");
        go(&mut c, json!({"cmd": "xlayer", "op": "set", "id": 2, "k": "radius", "v": 20.0}));
        go(&mut c, json!({"cmd": "xlayer", "op": "set", "id": 2, "k": "outline.width", "v": 99.0}));
        go(&mut c, json!({"cmd": "xlayer", "op": "set", "id": 2, "k": "anim.kind", "v": "spin"}));
        assert_eq!((c.xh.layer(2).unwrap().radius, c.xh.layer(2).unwrap().outline.width), (20.0, 16.0));
        go(&mut c, json!({"cmd": "xlayer", "op": "duplicate", "id": 2}));
        go(&mut c, json!({"cmd": "xlayer", "op": "move", "id": 4, "to": 0}));
        assert_eq!(c.xh.layers[0].id, 4);
        assert_eq!(c.xh.layers[0].name, "Circle copy");
        go(&mut c, json!({"cmd": "xlayer", "op": "rename", "id": 4, "name": "Big"}));
        assert_eq!(c.xh.layers[0].name, "Big");

        go(&mut c, json!({"cmd": "xlayer", "op": "set", "id": 99, "k": "radius", "v": 1.0}));
        assert_eq!(c.state()["xh"]["error"], "That layer no longer exists");
        go(&mut c, json!({"cmd": "xundo"}));
        assert_eq!(c.state()["xh"]["error"], "");

        let s = c.state();
        assert_eq!(s["xh"]["layers"][0]["name"], "Circle copy");
        assert!(s["xh"]["layers"][0]["hasImage"] == false && s["xh"]["layers"][0].get("data").is_none());
        assert_eq!(s["xh"]["canUndo"], true);
        assert_eq!(s["xh"]["canRedo"], true);
        while c.xh_history.can_undo() { go(&mut c, json!({"cmd": "xundo"})); }
        assert_eq!(c.xh.layers.len(), 1);
        assert_eq!(c.state()["xh"]["canUndo"], false);
        while c.xh_history.can_redo() { go(&mut c, json!({"cmd": "xredo"})); }
        assert_eq!(c.xh.layers.len(), 4);

        // Position and on/off stay out of history and survive undo.
        let steps = c.xh_history.can_undo();
        go(&mut c, json!({"cmd": "xh", "k": "offX", "v": 7.0}));
        go(&mut c, json!({"cmd": "xh", "k": "on", "v": true}));
        go(&mut c, json!({"cmd": "xundo"}));
        assert!(steps && c.xh.off_x == 7.0 && c.xh.on);

        // A whole crosshair loads as one step; the last layer can't be removed.
        let n = c.xh.layers.len();
        go(&mut c, json!({"cmd": "xhset", "v": {"lines": true, "dot": true, "circle": true, "color": "#ff0000"}}));
        assert_eq!(c.xh.layers.len(), 3);
        go(&mut c, json!({"cmd": "xundo"}));
        assert_eq!(c.xh.layers.len(), n);
        let mut one = blank();
        go(&mut one, json!({"cmd": "xlayer", "op": "remove", "id": 1}));
        assert_eq!(one.xh.layers.len(), 1);
        assert!(!one.state()["xh"]["error"].as_str().unwrap().is_empty());
    }

    #[test]
    fn image_layer_loads_and_shrinks() {
        let path = std::env::temp_dir().join("raven-test-image.png");
        {
            let mut enc = png::Encoder::new(std::fs::File::create(&path).unwrap(), 300, 200);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&[200u8, 30, 30, 255].repeat(300 * 200)).unwrap();
        }
        let mut c = blank();
        c.api(&json!({"cmd": "xlayer", "op": "add", "kind": "image"}));
        c.api(&json!({"cmd": "xlayer", "op": "image", "id": 2, "path": path.to_str().unwrap()}));
        let l = c.xh.layer(2).unwrap();
        let pic = l.img.as_ref().expect("loaded");
        assert_eq!((pic.w, pic.h), (128, 85));
        assert_eq!(c.state()["xh"]["layers"][1]["hasImage"], true);
        c.api(&json!({"cmd": "xlayer", "op": "image", "id": 2, "path": "C:/nope.png"}));
        assert!(c.state()["xh"]["error"].as_str().unwrap().starts_with("Couldn't open"));
        let back: Xh = serde_json::from_str(&serde_json::to_string(&c.xh).unwrap()).unwrap();
        assert_eq!(back, c.xh);
        let _ = std::fs::remove_file(path);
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
