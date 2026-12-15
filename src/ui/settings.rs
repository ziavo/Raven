//! Settings: Appearance, Startup, Backup, Hotkeys and Updates, plus the update popup.

use super::color;
use super::kit::{self, appear, ctl, panel, rows, shadow, toggle, Btn, Tooltipped};
use super::roblox::foot;
use super::theme::{alpha, is_light, mix, rgb, u, Palette, Prefs, ACCENTS, BASES, PRESETS};
use super::{Hit, Section, Store, Updates};
use crate::backend;
use gpui::{
    canvas, div, point, prelude::*, px, AnyElement, App, BoxShadow, Context, Div, ElementId, FontWeight, Hsla,
    PathPromptOptions, Rgba, SharedString, WeakEntity, Window,
};
use serde_json::{json, Value};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const HOTKEYS: &[(&str, &str)] = &[
    ("Display filter on/off", "Ctrl Alt N"),
    ("Preset in current game", "Ctrl Alt 1–9"),
    ("Switch game", "Ctrl Alt PgUp / PgDn"),
    ("Gamma up / down", "Ctrl Alt ↑ / ↓"),
    ("Crosshair on/off", "Ctrl Alt C"),
    ("Panic: filter off, screen back to normal", "Ctrl Alt 0"),
];

struct Page {
    msg: Option<String>,
    seq: u32,
}

impl Page {
    /// Shows a message under the Backup rows for 4 s, like 1.x `useMsg`.
    fn say(&mut self, text: String, cx: &mut Context<Self>) {
        self.msg = Some(text);
        self.seq += 1;
        let seq = self.seq;
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Page>, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |p, cx| {
                if p.seq == seq {
                    p.msg = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// A 30 px round swatch with the 1.x double ring (2 px gap, 4 px colour) drawn as layers behind it.
fn ringed(id: String, inner: Rgba, outer: Rgba, hover: Option<Rgba>, body: impl IntoElement) -> gpui::Stateful<Div> {
    let group: SharedString = id.clone().into();
    div()
        .id(ElementId::Name(id.into()))
        .group(group.clone())
        .relative()
        .flex_none()
        .size(u(30.))
        .child(div().absolute().top(u(-4.)).left(u(-4.)).size(u(38.)).rounded_full().bg(outer).when_some(hover, |d, h| d.group_hover(group, move |s| s.bg(h))))
        .child(div().absolute().top(u(-2.)).left(u(-2.)).size(u(34.)).rounded_full().bg(inner))
        .child(body)
}

/// Fixed colour swatches plus a "pick any colour" button (`.accents` in 1.x).
fn swatches(id: &str, value: u32, options: &[(u32, &str)], on_change: impl Fn(u32, &mut App) + 'static, window: &mut Window, cx: &mut App) -> Div {
    let p = Palette::get(cx);
    let f = Rc::new(on_change);
    let custom = !options.iter().any(|o| o.0 == value);
    let mut d = div().flex().items_center().gap(u(10.));
    for &(c, name) in options {
        let on = c == value;
        let f = f.clone();
        let pop = appear(format!("sw:{id}:{c}:{on}"), 200., window, cx);
        let dot = div()
            .absolute()
            .top_0()
            .left_0()
            .size(u(30.))
            .rounded_full()
            .bg(rgb(c))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(0xffffff))
            .when(on, |d| d.child(div().opacity(pop).child(kit::icon_stroke("check", 14. * (0.6 + 0.4 * pop), 3.))));
        let (outer, hover) = if on { (rgb(c), None) } else { (alpha(rgb(c), 0.), Some(alpha(rgb(c), 0.45))) };
        d = d.child(
            ringed(format!("sw:{id}:{c}"), if on { p.raise } else { p.panel }, outer, hover, dot)
                .cursor_pointer()
                .on_click(move |_, _, cx| f(c, cx))
                .tip(name),
        );
    }
    let f2 = f.clone();
    let pick = color::swatch(format!("sw:{id}:pick"), &color::hex(value), !custom, 30., move |h, _, cx| {
        if let Some(c) = color::parse(&h) { f2(c, cx); }
    }, window, cx);
    let outer = if custom { rgb(value) } else { alpha(p.panel, 0.) };
    d.child(div().ml(u(4.)).child(ringed(format!("sw:{id}:pk"), if custom { p.raise } else { p.panel }, outer, None, pick).tip("Pick any colour")))
}

fn appearance(window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let p = Palette::get(cx);
    let t = Prefs::get(cx).clone();

    // Columns like `repeat(auto-fill, minmax(132px, 1fr))`: measure the grid and refit.
    let width = window.use_keyed_state("st-theme-w", cx, |_, _| Rc::new(Cell::new(0f32))).read(cx).clone();
    let rem = window.rem_size();
    let cols = (((width.get() / (rem / px(16.))) + 10.) / 142.).floor().clamp(1., 9.) as u16;
    let measure = canvas(
        move |b, window, _| {
            let w: f32 = b.size.width.into();
            if (w - width.get()).abs() > 0.5 {
                width.set(w);
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();

    let cards = PRESETS.iter().map(|&(name, base, accent)| {
        let on = base == t.base && accent == t.accent;
        let ink = if is_light(base) { rgb(0) } else { rgb(0xffffff) };
        let tb = rgb(base);
        div()
            .id(ElementId::Name(format!("th:{name}").into()))
            .relative()
            .flex()
            .flex_col()
            .gap(u(8.))
            .pt(u(8.))
            .px(u(8.))
            .pb(u(10.))
            .rounded(u(14.))
            .bg(p.raise)
            .border_1()
            .border_color(p.line)
            .text_size(u(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if on { p.text } else { p.soft })
            .hover(|s| s.text_color(p.text))
            .cursor_pointer()
            .on_click(move |_, _, cx| Prefs::update(cx, |p| { p.base = base; p.accent = accent; }))
            .child(
                div()
                    .relative()
                    .flex()
                    .gap(u(4.))
                    .h(u(58.))
                    .p(u(5.))
                    .rounded(u(9.))
                    .bg(tb)
                    .border_1()
                    .border_color(gpui::rgba(0x88888833))
                    .child(div().w(gpui::relative(0.22)).h_full().rounded(u(5.)).bg(mix(tb, ink, 0.05)))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(u(4.))
                            .child(div().flex_1().rounded(u(5.)).bg(mix(tb, ink, 0.08)))
                            .child(div().flex_1().rounded(u(5.)).bg(mix(tb, ink, 0.08))),
                    )
                    .child(div().absolute().right(u(10.)).bottom(u(10.)).w(u(22.)).h(u(8.)).rounded(u(4.)).bg(rgb(accent))),
            )
            .child(name)
            .when(on, |d| d.child(div().absolute().top_0().left_0().size_full().rounded(u(14.)).border_2().border_color(p.acc)))
    });

    let themes = panel("st-themes", "Themes", Some("sun"), None, window, cx).child(
        rows(cx).child(div().relative().p(u(4.)).child(measure).child(div().grid().grid_cols(cols).gap(u(10.)).children(cards))),
    );

    let acc_name = ACCENTS.iter().find(|a| a.0 == t.accent).map(|a| a.1.to_string()).unwrap_or_else(|| format!("Custom {}", color::hex(t.accent).to_uppercase()));
    let accents = swatches("acc", t.accent, ACCENTS, |c, cx| Prefs::update(cx, |p| p.accent = c), window, cx);
    let bases = swatches("bg", t.base, BASES, |c, cx| Prefs::update(cx, |p| p.base = c), window, cx);
    let scale = format!("{}", t.scale);
    let seg = kit::seg("st-scale", &scale, &[("0.9", "90%", None), ("1", "100%", None), ("1.1", "110%", None), ("1.25", "125%", None)], false, |v, _, cx| {
        if let Ok(s) = v.parse::<f32>() { Prefs::update(cx, |p| p.scale = s); }
    }, window, cx);
    let motion = toggle("st-motion", t.motion, false, |on, _, cx| Prefs::update(cx, |p| p.motion = on), window, cx);
    let custom = panel("st-custom", "Customize", Some("pen"), None, window, cx).child(
        rows(cx)
            .child(kit::row("st-accent", "Accent colour", Some(acc_name.into()), false, false, window, cx).child(ctl(false).child(accents)))
            .child(kit::row("st-bg", "Background", Some("Panels and the sidebar are shaded from this. Light colours switch to dark text".into()), false, false, window, cx).child(ctl(false).child(bases)))
            .child(kit::row("st-scale", "Interface size", Some("Scales all text and controls".into()), false, false, window, cx).child(ctl(false).child(seg)))
            .child(kit::row("st-motion", "Animations", Some("Smooth transitions for pages, tabs and controls".into()), false, true, window, cx).child(ctl(false).child(motion))),
    );
    vec![themes.into_any_element(), custom.into_any_element()]
}

fn startup(s: &Value, window: &mut Window, cx: &mut App) -> Div {
    let auto = s["autostart"] == true;
    let hidden = s["startHidden"] == true;
    let t1 = toggle("st-auto", auto, false, |on, _, _| backend::cmd(json!({"cmd": "autostart", "on": on})), window, cx);
    let t2 = toggle("st-hidden", hidden, !auto, |on, _, _| backend::cmd(json!({"cmd": "starthidden", "on": on})), window, cx);
    let keep = toggle("st-keep", s["keepRunning"] == true, false, |on, _, _| backend::cmd(json!({"cmd": "keeprunning", "on": on})), window, cx);
    let cap = toggle("st-capture", s["hideCapture"] != false, false, |on, _, _| backend::cmd(json!({"cmd": "hidecapture", "on": on})), window, cx);
    let toast = toggle("st-toast", s["toast"] != false, false, |on, _, _| backend::cmd(json!({"cmd": "toast", "on": on})), window, cx);
    let fade = toggle("st-fade", s["fade"] != false, false, |on, _, _| backend::cmd(json!({"cmd": "fade", "on": on})), window, cx);
    panel("st-startup", "General", Some("power"), None, window, cx).child(
        rows(cx)
            .child(kit::row("st-capture", "Hide crosshair from recordings", Some("OBS, screenshots and screen shares won't show your crosshair. Off: they capture it".into()), false, false, window, cx).child(ctl(false).child(cap)))
            .child(kit::row("st-fade", "Fade between presets", Some("Blends the screen into the new look over a split second instead of snapping".into()), false, false, window, cx).child(ctl(false).child(fade)))
            .child(kit::row("st-toast", "Hotkey messages", Some("Shows a small message on screen when you use a hotkey in game".into()), false, false, window, cx).child(ctl(false).child(toast)))
            .child(kit::row("st-keep", "Keep running when closed", Some("The X button hides Raven to the tray so your filter, crosshair and hotkeys keep working. Off: the X quits Raven".into()), false, false, window, cx).child(ctl(false).child(keep)))
            .child(kit::row("st-auto", "Start with Windows", Some("Raven opens when you sign in, so your filter and crosshair are ready".into()), false, false, window, cx).child(ctl(false).child(t1)))
            .child(kit::row("st-hidden", "Start hidden in the tray", Some("When Windows starts Raven, skip the window".into()), !auto, true, window, cx).child(ctl(!auto).child(t2))),
    )
}

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    dow: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(st: *mut SystemTime);
}

/// Today's local date as YYYY-MM-DD.
fn local_date() -> String {
    let mut t = SystemTime::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}

/// Local date and time as YYYY-MM-DD HH-MM-SS, safe in a file name.
pub(super) fn local_stamp() -> String {
    let mut t = SystemTime::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)
}

/// Applies a backup's "ui" block. Also reads 1.x backups, which kept the theme as a JSON string.
fn apply_ui(ui: &Value, cx: &mut App) {
    let cur = Prefs::get(cx).clone();
    let next = if let Some(theme) = ui["theme"].as_str() {
        let t: Value = serde_json::from_str(theme).unwrap_or_default();
        let mut n = cur.clone();
        if let Some(c) = t["accent"].as_str().and_then(color::parse) { n.accent = c; }
        if let Some(c) = t["base"].as_str().and_then(color::parse) { n.base = c; }
        if let Some(s) = t["scale"].as_f64() { n.scale = s as f32; }
        if let Some(m) = t["motion"].as_bool() { n.motion = m; }
        if let Some(b) = ui["xhBg"].as_str() { n.xh_bg = b.into(); }
        if let Some(z) = ui["xhZoom"].as_str().and_then(|z| z.parse().ok()) { n.xh_zoom = z; }
        Some(n)
    } else {
        Prefs::from_backup(ui)
    };
    if let Some(mut n) = next {
        n.item = cur.item;
        Prefs::update(cx, |p| *p = n);
    }
}

fn backup(msg: Option<String>, this: WeakEntity<Page>, window: &mut Window, cx: &mut App) -> Div {
    let w1 = this.clone();
    let save = kit::button("st-export", "Save backup", Btn::Solid, None, move |_, _, cx| {
        let r = backend::export_backup(Prefs::get(cx).to_backup(), &local_date());
        let text = match r { Ok(path) => format!("Saved to {path}"), Err(e) => e };
        let _ = w1.update(cx, |p, cx| p.say(text, cx));
    }, cx);
    let load = kit::button("st-import", "Choose file", Btn::Plain, None, move |_, _, cx| {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        let this = this.clone();
        cx.spawn(async move |cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = cx.update(|cx| {
                let r = std::fs::read_to_string(&path).map_err(|e| format!("Couldn't read the file: {e}")).and_then(|t| backend::restore_backup(&t));
                match r {
                    Ok(ui) => apply_ui(&ui, cx),
                    Err(e) => { let _ = this.update(cx, |p, cx| p.say(e, cx)); }
                }
            });
        })
        .detach();
    }, cx);
    let has = msg.is_some();
    panel("st-backup", "Backup", Some("download"), None, window, cx).child(
        rows(cx)
            .child(kit::row("st-export", "Save a backup", Some("One file with your presets, crosshairs, FastFlags, theme and settings. Goes to your Downloads folder".into()), false, false, window, cx).child(ctl(false).child(save)))
            .child(kit::row("st-import", "Restore a backup", Some("Replaces everything with what's in the file".into()), false, !has, window, cx).child(ctl(false).child(load)))
            .when_some(msg, |d, m| d.child(kit::msg("st-backup", m, window, cx).mt(u(-6.)).mb(u(16.)))),
    )
}

fn keys(k: &str, cx: &App) -> Div {
    let p = Palette::get(cx);
    div().flex().gap(u(5.)).children(k.split(' ').map(|k| {
        div()
            .font_family("Segoe UI")
            .text_size(u(12.))
            .px(u(9.))
            .py(u(5.))
            .rounded(u(8.))
            .bg(p.bg)
            .border_1()
            .border_color(p.line)
            .shadow(vec![BoxShadow { color: Hsla::from(p.line), offset: point(px(0.), px(2.)), blur_radius: px(0.), spread_radius: px(0.), inset: false }])
            .text_color(p.soft)
            .child(k.to_string())
    }))
}

fn hotkeys(s: &Value, window: &mut Window, cx: &mut App) -> Div {
    let mut fails = crate::platform::hotkey_fails();
    for f in s["hotkeyFails"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
        if !fails.iter().any(|x| x == f) { fails.push(f.to_string()); }
    }
    let mut r = rows(cx);
    if !fails.is_empty() {
        r = r.child(foot(format!("Taken by another app, so these won't work: {}. Close that app and restart Raven.", fails.join(", ")), true, cx));
    }
    for (i, (label, k)) in HOTKEYS.iter().enumerate() {
        r = r.child(kit::row(format!("h-{i}"), *label, None, false, false, window, cx).child(ctl(false).child(keys(k, cx))));
    }
    panel("st-hotkeys", "Hotkeys", Some("key"), None, window, cx).child(r.child(foot("These work everywhere, including in game.", false, cx)))
}

fn badge(text: impl Into<SharedString>, cx: &App) -> Div {
    let p = Palette::get(cx);
    div().flex_none().px(u(11.)).py(u(5.)).rounded(u(9.)).bg(alpha(p.acc, 0.14)).text_color(p.acc2).text_size(u(12.)).font_weight(FontWeight::SEMIBOLD).child(text.into())
}

fn updates(window: &mut Window, cx: &mut App) -> Div {
    let up = cx.global::<Updates>().clone();
    let version = env!("CARGO_PKG_VERSION");
    let sub = match &up.available {
        Some((v, _)) => format!("Raven {v} is available"),
        None if !up.status.is_empty() => up.status.clone(),
        None => "Raven checks for updates every time it starts".into(),
    };
    let (label, sub2, btn) = if up.available.is_some() {
        let busy = up.busy;
        let b = kit::button("u-install", if busy { up.status.clone() } else { "Install & restart".into() }, Btn::Solid, None, move |_, _, cx| {
            if !busy { crate::updater::install(cx); }
        }, cx)
        .when(busy, |d| d.opacity(0.5));
        ("Install update", Some("Downloads, installs and restarts Raven. Your settings are kept.".into()), b)
    } else {
        ("Check for updates", None, kit::button("u-check", "Check now", Btn::Plain, None, |_, _, cx| crate::updater::check(true, cx), cx))
    };
    panel("st-updates", "Updates", Some("download"), None, window, cx).child(
        rows(cx)
            .child(kit::row("u-ver", "Installed version", Some(sub.into()), false, false, window, cx).child(ctl(false).child(badge(format!("v{version}"), cx))))
            .child(kit::row("u-check", label, sub2, false, true, window, cx).child(ctl(false).child(btn))),
    )
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = Store::get(cx).clone();
        let this = cx.entity().downgrade();
        let body: Vec<AnyElement> = match super::item(cx).as_str() {
            "startup" => vec![startup(&s, window, cx).into_any_element()],
            "backup" => vec![backup(self.msg.clone(), this, window, cx).into_any_element()],
            "hotkeys" => vec![hotkeys(&s, window, cx).into_any_element()],
            "updates" => vec![updates(window, cx).into_any_element()],
            _ => appearance(window, cx),
        };
        div().children(body)
    }
}

pub fn init(_: &mut Window, cx: &mut App) -> Section {
    Section { page: cx.new(|_| Page { msg: None, seq: 0 }).into(), aside: None, list: None }
}

pub fn hits(_: &Value, out: &mut Vec<Hit>) {
    for (i, (label, _)) in HOTKEYS.iter().enumerate() {
        out.push(Hit { label: label.to_string(), path: "Settings › Hotkeys".into(), item: "hotkeys", target: Some(format!("h-{i}")), run: None });
    }
    let list: &[(&str, &str, &'static str)] = &[
        ("Themes", "st-theme", "appearance"), ("Accent colour", "st-accent", "appearance"), ("Background", "st-bg", "appearance"),
        ("Interface size", "st-scale", "appearance"), ("Animations", "st-motion", "appearance"),
        ("Hide crosshair from recordings", "st-capture", "startup"), ("Fade between presets", "st-fade", "startup"), ("Hotkey messages", "st-toast", "startup"), ("Keep running when closed", "st-keep", "startup"), ("Start with Windows", "st-auto", "startup"), ("Start hidden in the tray", "st-hidden", "startup"),
        ("Save a backup", "st-export", "backup"), ("Restore a backup", "st-import", "backup"),
    ];
    for &(label, target, item) in list {
        let page = format!("{}{}", item[..1].to_uppercase(), &item[1..]);
        out.push(Hit { label: label.into(), path: format!("Settings › {page}"), item, target: Some(target.into()), run: None });
    }
    out.push(Hit { label: "Check for updates".into(), path: "Settings › Updates".into(), item: "updates", target: Some("u-check".into()), run: None });
}

/// The "update available" popup over the whole window, or None.
pub fn modal(window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let up = cx.global::<Updates>().clone();
    let (v, notes) = up.available.clone()?;
    if up.later_for.as_deref() == Some(v.as_str()) { return None; }
    let p = Palette::get(cx);
    let fade = appear(format!("modal:{v}"), 200., window, cx);
    let rise = appear(format!("modal-rise:{v}"), 250., window, cx);
    let busy = up.busy;
    let v2 = v.clone();
    let later = kit::button("m-later", "Later", Btn::Plain, None, move |_, _, cx| {
        if !busy {
            cx.update_global::<Updates, _>(|u, _| u.later_for = Some(v2.clone()));
            cx.refresh_windows();
        }
    }, cx)
    .flex_1()
    .h(u(44.))
    .when(busy, |d| d.opacity(0.5));
    let install = kit::button("m-install", "Install & restart", Btn::Solid, Some("download"), move |_, _, cx| {
        if !busy { crate::updater::install(cx); }
    }, cx)
    .flex_1()
    .h(u(44.))
    .when(busy, |d| d.opacity(0.5));
    let sub = |t: String| div().text_size(u(13.5)).text_color(p.dim).child(t);
    Some(
        div()
            .id("update-modal")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x07070acc))
            .opacity(fade)
            .child(
                div()
                    .id("update-box")
                    .w(u(440.))
                    .p(u(28.))
                    .rounded(u(24.))
                    .bg(p.panel)
                    .border_1()
                    .border_color(p.line)
                    .shadow(vec![shadow(0., 40., 100., 0x000000cc)])
                    .mt(u(24. * (1. - rise)))
                    .child(div().flex().child(badge("Update available", cx)))
                    .child(div().mt(u(14.)).mb(u(4.)).font_family("Segoe UI Variable Display").text_size(u(26.)).font_weight(FontWeight::BOLD).text_color(p.text).child(format!("Raven {v}")))
                    .child(sub(format!("You have v{}. Raven restarts after installing; your settings are kept.", env!("CARGO_PKG_VERSION"))))
                    .when(!notes.trim().is_empty(), |d| {
                        d.child(
                            div()
                                .id("update-notes")
                                .max_h(u(200.))
                                .overflow_y_scroll()
                                .mt(u(16.))
                                .px(u(16.))
                                .py(u(14.))
                                .rounded(u(14.))
                                .bg(p.raise)
                                .text_size(u(13.))
                                .text_color(p.soft)
                                .line_height(gpui::relative(1.6))
                                .child(notes.clone()),
                        )
                    })
                    .when(busy, |d| d.child(sub(up.status.clone())))
                    .child(div().flex().gap(u(10.)).mt(u(20.)).child(later).child(install)),
            )
            .into_any_element(),
    )
}
