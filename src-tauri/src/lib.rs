pub mod core;
pub mod crosshair;
pub mod gamma;
pub mod nv;
pub mod share;
pub mod win;

use crate::core::{latest_roblox, versions_dirs, Core};
use crate::crosshair::{Overlay, Xh};
use serde_json::Value;
use std::cell::OnceCell;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

static CORE: LazyLock<Mutex<Core>> = LazyLock::new(|| Mutex::new(Core::load()));

thread_local! {
    static OVERLAY: OnceCell<Overlay> = const { OnceCell::new() }; // main thread only
}

fn core() -> MutexGuard<'static, Core> {
    CORE.lock().unwrap_or_else(|e| e.into_inner())
}

fn push(app: &AppHandle) {
    let state = core().state();
    let _ = app.emit("state", state);
}

fn redraw(app: &AppHandle) {
    let (img, center) = {
        let c = core();
        (c.xh.on.then(|| crosshair::render(&c.xh)), c.crosshair_center())
    };
    let _ = app.run_on_main_thread(move || {
        OVERLAY.with(|o| {
            let o = o.get_or_init(Overlay::new);
            match &img {
                Some(img) => o.show(img, center.0, center.1),
                None => o.hide(),
            }
        })
    });
}

fn show_ui(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    } else if let Some(cfg) = app.config().app.windows.first() {
        let _ = WebviewWindowBuilder::from_config(app, cfg).and_then(|b| b.build());
    }
}

// ---------- NVIDIA Roblox profile: Smooth Motion + Ultra Low Latency ----------

fn read_smooth(c: &mut Core) {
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
fn set_nv(app: &AppHandle, change: impl FnOnce(&mut Core)) {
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
    push(app);
}

/// Re-links the profile when a new Roblox version shows up.
fn watch_roblox(app: &AppHandle) {
    let exe = latest_roblox();
    let needs = {
        let mut c = core();
        if !(c.smooth_want || c.latency_want) || c.roblox_seen.as_deref() == Some(exe.as_str()) { return; }
        c.roblox_seen = Some(exe);
        read_smooth(&mut c);
        (c.smooth_want && c.smooth_capable() && !c.smooth_on) || (c.latency_want && !c.latency_on)
    };
    if needs { set_nv(app, |_| {}); }
}

fn in_background(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let app = app.clone();
    std::thread::spawn(move || f(&app));
}

// ---------- commands ----------

#[tauri::command]
fn api(app: AppHandle, msg: Value) -> Value {
    match msg["cmd"].as_str().unwrap_or("") {
        "smooth" => {
            let on = msg["on"].as_bool().unwrap_or(false);
            in_background(&app, move |a| set_nv(a, |c| c.smooth_want = on));
        }
        "latency" => {
            let on = msg["on"].as_bool().unwrap_or(false);
            in_background(&app, move |a| set_nv(a, |c| c.latency_want = on));
        }
        "smoothrefresh" => in_background(&app, |a| {
            let want = {
                let mut c = core();
                c.roblox_seen = Some(latest_roblox());
                read_smooth(&mut c);
                c.smooth_want || c.latency_want
            };
            if want { set_nv(a, |_| {}) } else { push(a) }
        }),
        "unlock" => in_background(&app, |a| {
            win::run_elevated("--unlock");
            push(a);
        }),
        "quit" => app.exit(0),
        _ => {
            if core().api(&msg) { redraw(&app); }
        }
    }
    core().state()
}

#[tauri::command]
async fn thumbs(items: Vec<Xh>) -> Vec<String> {
    items.iter().map(crosshair::png_data_url).collect()
}

#[tauri::command]
fn export_presets(cat: String) -> String {
    core().export(&cat)
}

/// Number of presets added or replaced, or a message saying what was wrong with the code.
#[tauri::command]
fn import_presets(app: AppHandle, code: String) -> Result<usize, String> {
    let n = core().import(&code);
    push(&app);
    n
}

#[tauri::command]
fn export_crosshair(index: Option<usize>) -> String {
    core().export_xh(index)
}

#[tauri::command]
fn import_crosshair(app: AppHandle, code: String, name: String) -> Result<(), String> {
    let r = core().import_xh(&code, &name);
    push(&app);
    r
}

/// Saves a backup to Downloads and shows it in Explorer. Returns the file path.
#[tauri::command]
fn export_backup(ui: Value, stamp: String) -> Result<String, String> {
    core().save();
    let dir = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads");
    let path = dir.join(format!("Raven backup {stamp}.json"));
    let text = serde_json::to_string_pretty(&crate::core::backup(ui)).unwrap_or_default();
    std::fs::write(&path, text).map_err(|e| format!("Couldn't save the backup: {e}"))?;
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    Ok(path.display().to_string())
}

#[tauri::command]
fn restore_backup(app: AppHandle, text: String) -> Result<Value, String> {
    let ui = crate::core::restore(&text)?;
    {
        let mut c = core();
        *c = Core::load();
        c.apply();
    }
    redraw(&app);
    push(&app);
    Ok(ui)
}

// ---------- hotkeys ----------

fn hotkeys() -> Vec<(Shortcut, u32, String)> {
    let m = Some(Modifiers::CONTROL | Modifiers::ALT);
    let mut v = vec![
        (Shortcut::new(m, Code::KeyN), 1, "Ctrl+Alt+N".to_string()),
        (Shortcut::new(m, Code::ArrowUp), 2, "Ctrl+Alt+Up".into()),
        (Shortcut::new(m, Code::ArrowDown), 3, "Ctrl+Alt+Down".into()),
        (Shortcut::new(m, Code::PageUp), 4, "Ctrl+Alt+PgUp".into()),
        (Shortcut::new(m, Code::PageDown), 5, "Ctrl+Alt+PgDn".into()),
        (Shortcut::new(m, Code::KeyC), 6, "Ctrl+Alt+C".into()),
    ];
    let digits = [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4, Code::Digit5, Code::Digit6, Code::Digit7, Code::Digit8, Code::Digit9];
    for (i, d) in digits.into_iter().enumerate() {
        v.push((Shortcut::new(m, d), 11 + i as u32, format!("Ctrl+Alt+{}", i + 1)));
    }
    v
}

fn on_hotkey(app: &AppHandle, id: u32) {
    {
        let mut c = core();
        match id {
            1 => { let on = !c.active; c.set_active(on) }
            2 => c.nudge_gamma(0.1),
            3 => c.nudge_gamma(-0.1),
            4 | 5 => { c.cycle_cat(if id == 4 { -1 } else { 1 }); if !c.active { c.set_active(true) } }
            6 => { c.xh.on = !c.xh.on; c.dirty = true; }
            11..=19 => { c.select_in_cat((id - 11) as usize); if !c.active { c.set_active(true) } }
            _ => {}
        }
    }
    if id == 6 { redraw(app); }
    push(app);
}

// ---------- app ----------

pub fn run() {
    let keys = hotkeys();
    let lookup = keys.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_ui(app)))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        if let Some((_, id, _)) = lookup.iter().find(|(s, _, _)| s == shortcut) { on_hotkey(app, *id); }
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![api, thumbs, export_presets, import_presets, export_crosshair, import_crosshair, export_backup, restore_backup])
        .setup(move |app| {
            let handle = app.handle().clone();
            {
                let mut c = core();
                for (s, _, name) in &keys {
                    if app.global_shortcut().register(*s).is_err() { c.hotkey_fails.push(name.clone()); }
                }
                let on = c.active;
                c.set_active(on);
                read_smooth(&mut c);
                if c.smooth_on { c.smooth_want = true; }
                if c.latency_on { c.latency_want = true; }
            }
            redraw(&handle);
            crate::core::repair_autostart();
            if std::env::args().any(|a| a == "--autostart") && core().start_hidden {
                if let Some(w) = app.get_webview_window("main") { let _ = w.destroy(); }
            }

            let open = MenuItem::with_id(app, "open", "Open Raven", true, None::<&str>)?;
            let toggle = MenuItem::with_id(app, "toggle", "Toggle filter    Ctrl+Alt+N", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &toggle, &PredefinedMenuItem::separator(app)?, &exit])?;
            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().cloned().expect("bundled icon"))
                .tooltip("Raven")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_ui(app),
                    "toggle" => on_hotkey(app, 1),
                    "exit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::DoubleClick { .. } = e { show_ui(tray.app_handle()); }
                })
                .build(app)?;

            // New Roblox versions land in a Versions folder: react to that instead of polling.
            let h = handle.clone();
            if let Ok(mut w) = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                let Ok(e) = res else { return };
                if e.paths.iter().any(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("RobloxPlayerBeta.exe"))) {
                    in_background(&h, watch_roblox);
                }
            }) {
                use notify::Watcher;
                for d in versions_dirs() { let _ = w.watch(&d, notify::RecursiveMode::Recursive); }
                std::mem::forget(w); // lives for the whole app
            }
            in_background(&handle, watch_roblox);

            // Games reset the gamma ramp, so re-apply it; also persist and keep the overlay on top.
            let h = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(2));
                let xh_on = {
                    let mut c = core();
                    if c.active { c.apply(); }
                    if c.dirty { c.save(); }
                    c.xh.on
                };
                if xh_on {
                    let _ = h.run_on_main_thread(|| OVERLAY.with(|o| { if let Some(o) = o.get() { o.keep_on_top() } }));
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Raven")
        .run(|_, event| match event {
            // Closing the window destroys it (frees the WebView's RAM); Raven keeps running in the tray.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            RunEvent::Exit => {
                let mut c = core();
                c.save();
                gamma::restore();
                if c.vibrance { nv::set_vibrance(0.0); }
            }
            _ => {}
        });
}
