//! Tray icon, global hotkeys and single instance.

use crate::backend::{self, Msg, post};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use gpui::App;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attrs: *mut c_void, manual: i32, initial: i32, name: *const u16) -> *mut c_void;
    fn SetEvent(h: *mut c_void) -> i32;
    fn WaitForSingleObject(h: *mut c_void, ms: u32) -> u32;
    fn GetLastError() -> u32;
}

static SHOW_EVENT: OnceLock<usize> = OnceLock::new();
static FAILS: Mutex<Vec<String>> = Mutex::new(Vec::new());

thread_local! {
    /// Dropped on quit so the tray icon leaves the notification area.
    static LAST: RefCell<Option<TrayView>> = const { RefCell::new(None) };
    static KEEP: RefCell<Option<(Option<TrayIcon>, Option<GlobalHotKeyManager>)>> = const { RefCell::new(None) };
}

/// False when Raven is already running: that copy has been asked to show its window, so this one should exit.
/// Call at the very start of the UI path, before any window opens.
pub fn first_instance() -> bool {
    if SHOW_EVENT.get().is_some() || std::env::var("RAVEN_UI_ONLY").is_ok() { return true; }
    let name: Vec<u16> = "Local\\com.ziavo.raven.show\0".encode_utf16().collect();
    let h = unsafe { CreateEventW(std::ptr::null_mut(), 0, 0, name.as_ptr()) };
    if h.is_null() { return true; }
    if unsafe { GetLastError() } == 183 {
        unsafe { SetEvent(h) };
        return false;
    }
    let _ = SHOW_EVENT.set(h as usize);
    true
}

/// Called once at startup, on the UI thread, after the bus is up.
pub fn init(cx: &mut App) {
    if !first_instance() { std::process::exit(0); }
    if std::env::var("RAVEN_UI_ONLY").is_err() {
        std::thread::spawn(|| {
            use std::os::windows::process::CommandExt;
            let me = std::process::id().to_string();
            for image in ["raven.exe", "NightVis.exe"] {
                let _ = std::process::Command::new("taskkill").args(["/F", "/FI", &format!("PID ne {me}"), "/IM", image]).creation_flags(0x0800_0000).output();
            }
        });
    }
    if let Some(&h) = SHOW_EVENT.get() {
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(h as *mut c_void, u32::MAX) } == 0 { post(Msg::Show); }
        });
    }

    // 1.x kept its WebView data here; 2.0 has no WebView.
    std::thread::spawn(|| {
        let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("com.ziavo.raven");
        if std::fs::remove_dir_all(dir.join("EBWebView")).is_ok() { let _ = std::fs::remove_dir(&dir); }
    });

    let keys = hotkeys();
    let manager = GlobalHotKeyManager::new().ok();
    let mut ids = Vec::new();
    let mut fails = Vec::new();
    for (key, id, name) in keys {
        match &manager {
            Some(m) if m.register(key).is_ok() => ids.push((key.id(), id)),
            _ => fails.push(name),
        }
    }
    backend::core().hotkey_fails.extend(fails.iter().cloned());
    *FAILS.lock().unwrap_or_else(|e| e.into_inner()) = fails;
    std::thread::spawn(move || {
        for e in GlobalHotKeyEvent::receiver() {
            if e.state == HotKeyState::Pressed {
                if let Some(&(_, id)) = ids.iter().find(|(k, _)| *k == e.id) { backend::on_hotkey(id); }
            }
        }
    });

    let tray = tray();
    std::thread::spawn(|| {
        for e in MenuEvent::receiver() {
            match e.id.as_ref() {
                "open" => post(Msg::Show),
                "toggle" => backend::on_hotkey(1),
                "xh" => backend::on_hotkey(6),
                "exit" => post(Msg::Quit),
                id => {
                    if let Some(i) = id.strip_prefix("p:").and_then(|n| n.parse().ok()) { backend::pick_preset(i); }
                }
            }
        }
    });
    std::thread::spawn(|| {
        for e in TrayIconEvent::receiver() {
            if let TrayIconEvent::DoubleClick { .. } = e { post(Msg::Show); }
        }
    });

    KEEP.with(|k| *k.borrow_mut() = Some((tray, manager)));
    cx.on_app_quit(|_| {
        KEEP.with(|k| k.borrow_mut().take());
        async {}
    })
    .detach();
}

const TRAY_MAX_PRESETS: usize = 40;

/// What the tray menu shows: (preset names with categories, selected, filter on, crosshair on).
type TrayView = (Vec<(String, String)>, i64, bool, bool);

fn tray_view() -> TrayView {
    let c = backend::core();
    (c.presets.iter().take(TRAY_MAX_PRESETS).map(|p| (p.cat.clone(), p.name.clone())).collect(), c.selected, c.active, c.xh.on)
}

fn tray_menu(v: &TrayView) -> Option<Menu> {
    let (presets, selected, active, xh) = v;
    let menu = Menu::new();
    menu.append(&MenuItem::with_id("open", "Open Raven", true, None)).ok()?;
    menu.append(&CheckMenuItem::with_id("toggle", "Toggle filter    Ctrl+Alt+N", true, *active, None)).ok()?;
    menu.append(&CheckMenuItem::with_id("xh", "Toggle crosshair    Ctrl+Alt+C", true, *xh, None)).ok()?;
    if !presets.is_empty() {
        menu.append(&PredefinedMenuItem::separator()).ok()?;
        let mut cats: Vec<&str> = vec![];
        for (cat, _) in presets {
            if !cats.contains(&cat.as_str()) { cats.push(cat); }
        }
        for cat in cats {
            let sub = Submenu::new(cat, true);
            for (i, (_, name)) in presets.iter().enumerate().filter(|(_, (c, _))| c == cat) {
                sub.append(&CheckMenuItem::with_id(format!("p:{i}"), name, true, i as i64 == *selected, None)).ok()?;
            }
            menu.append(&sub).ok()?;
        }
    }
    menu.append_items(&[&PredefinedMenuItem::separator(), &MenuItem::with_id("exit", "Exit", true, None)]).ok()?;
    Some(menu)
}

/// Rebuilds the tray menu if the presets, selection, filter or crosshair changed. UI thread only.
pub fn refresh_tray() {
    let v = tray_view();
    if LAST.with(|l| l.borrow().as_ref() == Some(&v)) { return; }
    let Some(menu) = tray_menu(&v) else { return };
    KEEP.with(|k| {
        if let Some((Some(t), _)) = k.borrow().as_ref() { t.set_menu(Some(Box::new(menu))); }
    });
    LAST.with(|l| *l.borrow_mut() = Some(v));
}

fn tray() -> Option<TrayIcon> {
    let v = tray_view();
    let menu = tray_menu(&v)?;
    LAST.with(|l| *l.borrow_mut() = Some(v));
    TrayIconBuilder::new()
        .with_icon(Icon::from_resource(1, None).ok()?)
        .with_tooltip("Raven")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok()
}

/// Hotkey ids: see `backend::on_hotkey`.
fn hotkeys() -> Vec<(HotKey, u32, String)> {
    let m = Some(Modifiers::CONTROL | Modifiers::ALT);
    let mut v = vec![
        (HotKey::new(m, Code::KeyN), 1, "Ctrl+Alt+N".to_string()),
        (HotKey::new(m, Code::ArrowUp), 2, "Ctrl+Alt+Up".into()),
        (HotKey::new(m, Code::ArrowDown), 3, "Ctrl+Alt+Down".into()),
        (HotKey::new(m, Code::PageUp), 4, "Ctrl+Alt+PgUp".into()),
        (HotKey::new(m, Code::PageDown), 5, "Ctrl+Alt+PgDn".into()),
        (HotKey::new(m, Code::KeyC), 6, "Ctrl+Alt+C".into()),
        (HotKey::new(m, Code::Digit0), 7, "Ctrl+Alt+0".into()),
    ];
    let digits = [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4, Code::Digit5, Code::Digit6, Code::Digit7, Code::Digit8, Code::Digit9];
    for (i, d) in digits.into_iter().enumerate() {
        v.push((HotKey::new(m, d), 11 + i as u32, format!("Ctrl+Alt+{}", i + 1)));
    }
    v
}

/// Hotkeys that failed to register, shown on Settings › Hotkeys.
pub fn hotkey_fails() -> Vec<String> {
    FAILS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
