//! Owns the shared Core and the message bus between background threads and the UI thread.

use crate::core::{latest_roblox, versions_dirs, Core};
use crate::crosshair::{self, Overlay, Scene};
use crate::{gamma, nv, win};
use serde_json::Value;
use std::cell::{OnceCell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, Once, OnceLock};
use std::time::{Duration, Instant};

static CORE: LazyLock<Mutex<Core>> = LazyLock::new(|| Mutex::new(Core::load()));

thread_local! {
    static OVERLAY: OnceCell<Overlay> = const { OnceCell::new() }; // UI thread only
}

pub fn core() -> MutexGuard<'static, Core> {
    CORE.lock().unwrap_or_else(|e| e.into_inner())
}

/// What background threads ask the UI thread to do.
pub enum Msg {
    /// Core changed: rebuild the state snapshot and repaint.
    Changed,
    /// Crosshair changed: redraw the overlay window (must happen on the UI thread).
    Redraw,
    /// Re-assert the overlay's topmost position (games can cover it).
    OnTop,
    /// Show a hotkey message.
    Toast(String),
    /// Hide the message if it is still the one with this number.
    ToastHide(u64),
    /// Bring the main window back (tray, second instance).
    Show,
    Quit,
}

static BUS: OnceLock<async_channel::Sender<Msg>> = OnceLock::new();

pub fn bus() -> async_channel::Receiver<Msg> {
    let (tx, rx) = async_channel::unbounded();
    let _ = BUS.set(tx);
    rx
}

pub fn post(m: Msg) {
    if let Some(tx) = BUS.get() { let _ = tx.try_send(m); }
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) }; // UI thread only
}

static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Redraws the crosshair overlay: rebuilds the prepared scene if the crosshair changed, then draws the
/// current frame. Also runs for every animation tick. UI thread only.
pub fn redraw_now() {
    TICK_QUEUED.store(false, Ordering::Release);
    let (on, center) = {
        let c = core();
        if c.xh.on {
            SCENE.with(|s| {
                let mut s = s.borrow_mut();
                if s.as_ref().is_none_or(|sc| !sc.same(&c.xh)) { *s = Some(Scene::new(&c.xh)); }
            });
        }
        (c.xh.on, c.crosshair_center())
    };
    let animated = OVERLAY.with(|o| {
        let o = o.get_or_init(Overlay::new);
        if !on {
            o.hide();
            return false;
        }
        SCENE.with(|s| {
            let mut s = s.borrow_mut();
            let Some(sc) = s.as_mut() else { return false };
            o.show(sc.frame(EPOCH.elapsed().as_secs_f64()), center.0, center.1);
            sc.animated()
        })
    });
    animate(animated);
}

// ---------- animation timer ----------

static TICK_QUEUED: AtomicBool = AtomicBool::new(false);
static TIMER: LazyLock<(Mutex<bool>, Condvar)> = LazyLock::new(|| (Mutex::new(false), Condvar::new()));
static TIMER_THREAD: Once = Once::new();

/// Starts or stops the frame timer. The thread sleeps on a condvar when idle, and only exists once
/// something has animated, so static crosshairs cost nothing.
fn animate(want: bool) {
    let (lock, cv) = &*TIMER;
    let mut running = lock.lock().unwrap_or_else(|e| e.into_inner());
    if *running == want { return; }
    *running = want;
    if want { TIMER_THREAD.call_once(|| { std::thread::spawn(tick_loop); }); }
    cv.notify_all();
}

/// Asks the UI thread for a frame at most once per crosshair::FPS, skipping ticks it hasn't drawn yet.
fn tick_loop() {
    let (lock, cv) = &*TIMER;
    let mut next = Instant::now();
    let mut running = lock.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        while !*running { running = cv.wait(running).unwrap_or_else(|e| e.into_inner()); }
        let now = Instant::now();
        if now >= next {
            if !TICK_QUEUED.swap(true, Ordering::AcqRel) { post(Msg::Redraw); }
            next = now + crosshair::frame_period();
        }
        running = cv.wait_timeout(running, next.saturating_duration_since(Instant::now())).unwrap_or_else(|e| e.into_inner()).0;
    }
}

pub fn keep_overlay_on_top() {
    OVERLAY.with(|o| { if let Some(o) = o.get() { o.keep_on_top() } });
}

/// Same commands the 1.x interface sent. Call from the UI thread.
pub fn cmd(msg: Value) {
    match msg["cmd"].as_str().unwrap_or("") {
        "smooth" => {
            let on = msg["on"].as_bool().unwrap_or(false);
            in_background(move || set_nv(|c| c.smooth_want = on));
        }
        "latency" => {
            let on = msg["on"].as_bool().unwrap_or(false);
            in_background(move || set_nv(|c| c.latency_want = on));
        }
        "smoothrefresh" => in_background(|| {
            let want = {
                let mut c = core();
                c.roblox_seen = Some(latest_roblox());
                read_smooth(&mut c);
                c.smooth_want || c.latency_want
            };
            if want { set_nv(|_| {}) } else { post(Msg::Changed) }
        }),
        "unlock" => in_background(|| {
            win::run_elevated("--unlock");
            post(Msg::Changed);
        }),
        "restart" => {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("shutdown").args(["/r", "/t", "15", "/c", "Raven: restarting to finish unlocking the gamma range"]).creation_flags(0x0800_0000).spawn();
        }
        "quit" => post(Msg::Quit),
        "select" | "active" => faded(|c| { c.api(&msg); }),
        _ => {
            cancel_fade(); // an instant change (slider drag) cancels a running fade
            if core().api(&msg) { redraw_now(); }
        }
    }
    save_if_dirty();
    post(Msg::Changed);
}

// ---------- preset fade ----------

/// While set, Core::apply does nothing: the caller is changing state and will write the screen itself.
pub static HOLD: AtomicBool = AtomicBool::new(false);
static FADE_GEN: AtomicU64 = AtomicU64::new(0);
static FADING: AtomicBool = AtomicBool::new(false);
const FADE_STEPS: u32 = 9;
const FADE_STEP_MS: u64 = 17;

pub fn lerp_vals(a: &gamma::Vals, b: &gamma::Vals, t: f64) -> gamma::Vals {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn on_screen(c: &Core) -> gamma::Vals {
    if c.active { c.vals } else { [0.0; 15] }
}

fn cancel_fade() {
    FADE_GEN.fetch_add(1, Ordering::AcqRel);
    FADING.store(false, Ordering::Release);
}

/// Runs a state change that picks a new look (preset, on/off) and blends the screen over ~150 ms.
/// Core ends up exactly as without the fade: the last step is a normal Core::apply.
fn faded(change: impl FnOnce(&mut Core)) {
    let mut c = core();
    if !c.fade {
        change(&mut c);
        return;
    }
    let from = on_screen(&c);
    HOLD.store(true, Ordering::Relaxed);
    change(&mut c);
    HOLD.store(false, Ordering::Relaxed);
    let to = on_screen(&c);
    let id = FADE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    if from == to {
        FADING.store(false, Ordering::Release);
        c.apply();
        return;
    }
    FADING.store(true, Ordering::Release);
    drop(c);
    std::thread::spawn(move || {
        for k in 1..FADE_STEPS {
            if FADE_GEN.load(Ordering::Acquire) != id { return; }
            gamma::apply(&lerp_vals(&from, &to, k as f64 / FADE_STEPS as f64));
            std::thread::sleep(Duration::from_millis(FADE_STEP_MS));
        }
        let mut c = core();
        if FADE_GEN.load(Ordering::Acquire) == id {
            c.apply();
            FADING.store(false, Ordering::Release);
        }
        drop(c);
        post(Msg::Changed);
    });
}

pub fn in_background(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(f);
}

// ---------- NVIDIA Roblox profile: Smooth Motion + Ultra Low Latency ----------

pub fn read_smooth(c: &mut Core) {
    if c.gpu.is_none() { return; }
    match nv::get(&latest_roblox()) {
        Ok((apis, latency)) => {
            c.smooth_on = apis == nv::APIS;
            c.latency_on = latency;
        }
        Err(e) => c.smooth_error = format!("Couldn't read the NVIDIA driver (code {e})"),
    }
}

/// Writes both profile settings in one elevated run. Blocks on the UAC prompt, so call it off the UI thread.
fn set_nv(change: impl FnOnce(&mut Core)) {
    let args = {
        let mut c = core();
        if c.gpu.is_none() { return; }
        change(&mut c);
        c.dirty = true;
        let apis = if c.smooth_want && c.smooth_capable() { nv::APIS } else { 0 };
        format!("--nv {apis} {}", c.latency_want as u8)
    };
    let err = match win::run_elevated(&args) {
        None => "Admin permission is needed to change driver settings".to_string(),
        Some(0) => String::new(),
        Some(code) => format!("NVIDIA driver refused the change (code {code})"),
    };
    {
        let mut c = core();
        c.smooth_error = err;
        read_smooth(&mut c);
    }
    post(Msg::Changed);
}

/// Re-links the profile when a new Roblox version shows up.
fn watch_roblox() {
    let exe = latest_roblox();
    let needs = {
        let mut c = core();
        if !(c.smooth_want || c.latency_want) || c.roblox_seen.as_deref() == Some(exe.as_str()) { return; }
        c.roblox_seen = Some(exe);
        read_smooth(&mut c);
        (c.smooth_want && c.smooth_capable() && !c.smooth_on) || (c.latency_want && !c.latency_on)
    };
    if needs { set_nv(|_| {}); }
}

// ---------- hotkey actions ----------

/// Hotkey ids: 1 filter, 2/3 gamma up/down, 4/5 previous/next game, 6 crosshair, 11..19 preset 1..9.
pub fn on_hotkey(id: u32) {
    let change = move |c: &mut Core| match id {
        1 => { let on = !c.active; c.set_active(on) }
        2 => c.nudge_gamma(0.1),
        3 => c.nudge_gamma(-0.1),
        4 | 5 => { c.cycle_cat(if id == 4 { -1 } else { 1 }); if !c.active { c.set_active(true) } }
        6 => { c.xh.on = !c.xh.on; c.dirty = true; }
        7 => c.set_active(false),
        11..=19 => { c.select_in_cat((id - 11) as usize); if !c.active { c.set_active(true) } }
        _ => {}
    };
    if matches!(id, 1 | 4 | 5 | 7 | 11..=19) {
        faded(change);
    } else {
        if matches!(id, 2 | 3) { cancel_fade(); }
        change(&mut core());
    }
    save_if_dirty();
    if id == 6 { post(Msg::Redraw); }
    hotkey_toast(id);
    post(Msg::Changed);
}

/// Tells the person what the hotkey just did, from the state it left behind.
fn hotkey_toast(id: u32) {
    let text = {
        let c = core();
        if !c.toast { return; }
        match id {
            1 | 7 => if c.active { "Night · filter on".to_string() } else { "Filter off".to_string() },
            2 | 3 => format!("Gamma {:+.2}", c.vals[3]).trim_end_matches('0').trim_end_matches('.').to_string(),
            6 => format!("Crosshair {}", if c.xh.on { "on" } else { "off" }),
            4 | 5 | 11..=19 => match usize::try_from(c.selected).ok().and_then(|i| c.presets.get(i)) {
                Some(p) => p.name.clone(),
                None => return,
            },
            _ => return,
        }
    };
    post(Msg::Toast(text));
}

/// Tray menu: selects preset `i` and turns the filter on.
pub fn pick_preset(i: usize) {
    {
        let mut c = core();
        c.select(i as i64);
        if !c.active { c.set_active(true) }
    }
    save_if_dirty();
    post(Msg::Changed);
}

// ---------- startup and shutdown ----------

/// Applies saved state and starts the background workers. Call once from the UI thread.
pub fn start() {
    {
        let mut c = core();
        let on = c.active;
        c.set_active(on);
        read_smooth(&mut c);
        if c.smooth_on { c.smooth_want = true; }
        if c.latency_on { c.latency_want = true; }
    }
    redraw_now();
    crate::core::repair_autostart();

    // New Roblox versions land in a Versions folder: react to that instead of polling.
    if let Ok(mut w) = notify::recommended_watcher(|res: notify::Result<notify::Event>| {
        let Ok(e) = res else { return };
        if e.paths.iter().any(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("RobloxPlayerBeta.exe"))) {
            in_background(watch_roblox);
        }
    }) {
        use notify::Watcher;
        for d in versions_dirs() { let _ = w.watch(&d, notify::RecursiveMode::Recursive); }
        std::mem::forget(w); // lives for the whole app
    }
    in_background(watch_roblox);

    // Windows has no event for gamma changes. Games and drivers reset it when focus or the display mode changes,
    // so re-apply right after those events instead of on a timer.
    crate::win::hdr_refresh();
    crate::win::watch_screen(screen_changed);
    // Safety net for resets that send no event: a 10 second read-back that only writes when the ramp changed.
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(10));
        let mut c = core();
        if c.active && c.ok && !FADING.load(Ordering::Acquire) && gamma::drifted(&c.vals) { c.apply(); }
    });
}

pub fn shutdown() {
    cancel_fade();
    let mut c = core();
    c.save();
    gamma::restore();
    if c.vibrance { nv::set_vibrance(0.0); }
}

// ---------- backups ----------

/// Saves a backup to Downloads and shows it in Explorer. Returns the file path.
pub fn export_backup(ui: Value, stamp: &str) -> Result<String, String> {
    core().save();
    let dir = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads");
    let path = dir.join(format!("Raven backup {stamp}.json"));
    let text = serde_json::to_string_pretty(&crate::core::backup(ui)).unwrap_or_default();
    std::fs::write(&path, text).map_err(|e| format!("Couldn't save the backup: {e}"))?;
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    Ok(path.display().to_string())
}

/// Restores a backup file's text. Returns its ui block. UI thread only (redraws the overlay).
pub fn restore_backup(text: &str) -> Result<Value, String> {
    let ui = crate::core::restore(text)?;
    {
        let mut c = core();
        *c = Core::load();
        c.apply();
    }
    redraw_now();
    post(Msg::Changed);
    Ok(ui)
}

static SETTLING: AtomicBool = AtomicBool::new(false);

/// A game usually resets the ramp a moment after it gets focus, so re-apply twice: soon, and once it has settled.
fn screen_changed() {
    if SETTLING.swap(true, Ordering::AcqRel) { return; }
    std::thread::spawn(|| {
        for wait in [300, 1500] {
            std::thread::sleep(Duration::from_millis(wait));
            let hdr = crate::win::hdr_cached();
            crate::win::hdr_refresh();
            if hdr != crate::win::hdr_cached() { post(Msg::Changed); }
            let xh_on = {
                let mut c = core();
                if c.active && !FADING.load(Ordering::Acquire) { c.apply(); }
                c.xh.on
            };
            if xh_on { post(Msg::OnTop); }
        }
        SETTLING.store(false, Ordering::Release);
    });
}

/// Settings are written when they change, so nothing needs a timer to persist them.
fn save_if_dirty() {
    let mut c = core();
    if c.dirty { c.save(); }
}

#[cfg(test)]
mod tests {
    use super::lerp_vals;

    #[test]
    fn lerp_ends_and_middle() {
        let a = [0.0; 15];
        let mut b = [0.0; 15];
        b[3] = 0.5;
        b[14] = -1.0;
        assert_eq!(lerp_vals(&a, &b, 0.0), a);
        assert_eq!(lerp_vals(&a, &b, 1.0), b);
        let m = lerp_vals(&a, &b, 0.5);
        assert!((m[3] - 0.25).abs() < 1e-12 && (m[14] + 0.5).abs() < 1e-12);
    }
}
