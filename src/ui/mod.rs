//! Raven's window: sidebar, top bar, list / content / aside columns. Sections plug in their views.

pub mod color;
pub mod display;
pub mod input;
pub mod kit;
pub mod layers;
pub mod roblox;
pub mod settings;
pub mod theme;
pub mod xhair;

use crate::backend::{self, Msg};
use gpui::{
    actions, div, prelude::*, px, AnyView, App, Bounds, Context, Entity, FontStyle, FontWeight, Global, KeyBinding,
    ScrollHandle, SharedString, TitlebarOptions, Window, WindowBounds, WindowControlArea, WindowOptions,
};
use input::{InputEvent, TextInput};
use kit::{icon, raven_mark, tween, Flash, Tooltipped, Tweens};
use serde_json::Value;
use std::time::Instant;
use theme::{alpha, rgb, u, Palette, Prefs};

// ---------- shared state the pages read ----------

/// Snapshot of `Core::state()`, the same JSON the 1.x interface rendered from. Refreshed on `Msg::Changed`.
pub struct Store {
    pub s: Value,
}
impl Global for Store {}

impl Store {
    pub fn get(cx: &App) -> &Value {
        &cx.global::<Store>().s
    }

    pub fn refresh(cx: &mut App) {
        let s = backend::core().state();
        cx.set_global(Store { s });
        crate::platform::refresh_tray();
        cx.refresh_windows();
    }
}

/// Updater state shown in the sidebar and on Settings › Updates. Filled in by the updater.
#[derive(Default, Clone)]
pub struct Updates {
    /// Newer version found: (version, release notes).
    pub available: Option<(String, String)>,
    pub status: String,
    pub busy: bool,
    /// The user chose "Later" for this version, so the popup stays closed.
    pub later_for: Option<String>,
}
impl Global for Updates {}

/// Which page is showing. Pages read this to know their current item.
pub fn item(cx: &App) -> String {
    Prefs::get(cx).item.clone()
}

/// Switch page (also used by search results and links between pages).
pub fn go(item: &str, target: Option<&str>, cx: &mut App) {
    let item = item.to_string();
    Prefs::update(cx, |p| p.item = item);
    kit::reset_appear("view:", cx);
    if let Some(t) = target {
        cx.set_global(Flash(Some((t.to_string().into(), Instant::now()))));
    }
}

// ---------- navigation ----------

pub struct Cat {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    /// (item id, name, icon, blurb)
    pub items: &'static [(&'static str, &'static str, &'static str, &'static str)],
}

pub const CATS: &[Cat] = &[
    Cat { id: "display", name: "Display", icon: "sun", items: &[("display", "Display filter", "sun", "Brighten dark games with a gamma curve. Works in any game, no injection.")] },
    Cat {
        id: "crosshair", name: "Crosshair", icon: "target", items: &[
            ("library", "Library", "grid", "Ready-made crosshairs. Click one to use it."),
            ("saved", "My crosshairs", "bookmark", "Crosshairs you saved from the Designer or Library."),
            ("designer", "Designer", "pen", "Build your own crosshair. Changes show live on screen."),
            ("position", "Position", "move", "Where the crosshair sits on your screen."),
        ],
    },
    Cat {
        id: "roblox", name: "Roblox", icon: "cube", items: &[
            ("flags", "FastFlags", "flag", "Roblox-allowlisted tweaks for visibility and FPS."),
            ("smooth", "NVIDIA", "bolt", "Driver settings for Roblox: Smooth Motion and Ultra Low Latency."),
        ],
    },
    Cat {
        id: "settings", name: "Settings", icon: "cog", items: &[
            ("appearance", "Appearance", "sun", "Themes, colours and interface size."),
            ("startup", "General", "power", "How Raven starts, closes and shows."),
            ("backup", "Backup", "bookmark", "Save everything to one file, or restore it on another PC."),
            ("hotkeys", "Hotkeys", "key", "Global shortcuts that work in game."),
            ("updates", "Updates", "download", "Version and updates."),
        ],
    },
];

pub fn cat_of(item: &str) -> &'static Cat {
    CATS.iter().find(|c| c.items.iter().any(|i| i.0 == item)).unwrap_or(&CATS[0])
}

fn item_of(item: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    *cat_of(item).items.iter().find(|i| i.0 == item).unwrap_or(&CATS[0].items[0])
}

/// A search result. `run` is a command sent when it's picked (e.g. select a preset).
pub struct Hit {
    pub label: String,
    pub path: String,
    pub item: &'static str,
    pub target: Option<String>,
    pub run: Option<Value>,
}

/// What a section contributes to the window. `list` replaces the generic item list column.
pub struct Section {
    pub page: AnyView,
    pub aside: Option<AnyView>,
    pub list: Option<AnyView>,
}

actions!(raven, [FocusSearch, ToggleRail]);

// ---------- the window ----------

pub struct Raven {
    search: Entity<TextInput>,
    q: String,
    display: Section,
    xhair: Section,
    roblox: Section,
    settings: Section,
    scroll: ScrollHandle,
}

impl Raven {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new(cx, "Search element"));
        cx.subscribe(&search, |this, input, e, cx| match e {
            InputEvent::Changed => {
                this.q = input.read(cx).text().to_string();
                cx.notify();
            }
            InputEvent::Enter => {
                if let Some(h) = this.hits(cx).into_iter().next() { this.pick(h, cx); }
            }
            InputEvent::Escape => input.update(cx, |i, cx| i.set_text("", cx)),
        })
        .detach();
        Raven {
            search,
            q: String::new(),
            display: display::init(window, cx),
            xhair: xhair::init(window, cx),
            roblox: roblox::init(window, cx),
            settings: settings::init(window, cx),
            scroll: ScrollHandle::new(),
        }
    }

    fn hits(&self, cx: &App) -> Vec<Hit> {
        let t = self.q.trim().to_lowercase();
        if t.is_empty() { return vec![]; }
        let s = Store::get(cx);
        let mut all = vec![];
        display::hits(s, &mut all);
        xhair::hits(s, &mut all);
        roblox::hits(s, &mut all);
        settings::hits(s, &mut all);
        all.into_iter().filter(|h| h.label.to_lowercase().contains(&t) || h.path.to_lowercase().contains(&t)).take(40).collect()
    }

    fn pick(&mut self, h: Hit, cx: &mut Context<Self>) {
        go(h.item, h.target.as_deref(), cx);
        if let Some(cmd) = h.run { backend::cmd(cmd); }
        self.search.update(cx, |i, cx| i.set_text("", cx));
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
    }

    fn section(&self, cat: &str) -> &Section {
        match cat {
            "crosshair" => &self.xhair,
            "roblox" => &self.roblox,
            "settings" => &self.settings,
            _ => &self.display,
        }
    }
}

impl Render for Raven {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(cx);
        let prefs = Prefs::get(cx).clone();
        window.set_rem_size(px(16.0 * prefs.scale));
        let s = Store::get(cx).clone();
        let item = prefs.item.clone();
        let cat = cat_of(&item);
        let (_, item_name, _, blurb) = item_of(&item);
        let q = !self.q.trim().is_empty();
        let tabs = cat.id == "crosshair" && !q;
        let sec = self.section(cat.id);
        let aside = sec.aside.clone();
        let rail = tween("rail", if prefs.rail { 1.0 } else { 0.0 }, 300.0, window, cx);
        let hide = tween("aside", if prefs.no_aside || aside.is_none() { 1.0 } else { 0.0 }, 300.0, window, cx);
        let view_a = kit::appear(format!("view:{item}"), 380.0, window, cx);

        // ---- sidebar ----
        let cats = CATS.iter().map(|c| {
            let on = c.id == cat.id && !q;
            let first = c.items[0].0;
            let live = (c.id == "crosshair" && s["xh"]["on"] == true) || (c.id == "display" && s["active"] == true);
            div()
                .id(SharedString::from(format!("cat:{}", c.id)))
                .relative()
                .flex()
                .items_center()
                .gap(u(14.))
                .h(u(48.))
                .px(u(14.))
                .rounded(u(14.))
                .text_size(u(15.))
                .text_color(if on { p.text } else { p.dim })
                .when(on, |d| d.bg(p.raise).font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.hover(|s| s.text_color(p.text)))
                .cursor_pointer()
                .when(rail > 0.5, |d| d.tip(c.name))
                .on_click(move |_, _, cx| go(first, None, cx))
                .when(on, |d| {
                    d.child(div().absolute().left(u(-16.)).top(u(12.)).bottom(u(12.)).w(u(4.)).rounded_r(u(4.)).bg(p.acc).shadow(vec![kit::glow(p.acc, 14.)]))
                })
                .child(icon(c.icon, 19.).text_color(if on { p.acc2 } else { p.dim }))
                .child(div().flex_1().whitespace_nowrap().opacity(1.0 - rail).child(c.name))
                .when(live, |d| {
                    d.child(
                        div()
                            .when(rail > 0.5, |d| d.absolute().top(u(10.)).right(u(10.)))
                            .size(u(7.))
                            .rounded_full()
                            .bg(p.acc)
                            .shadow(vec![kit::glow(p.acc, 8.)]),
                    )
                })
        });

        let sidebar = div()
            .w(u(236. - 156. * rail))
            .flex_none()
            .h_full()
            .bg(p.side)
            .flex()
            .flex_col()
            .px(u(16.))
            .pb(u(16.))
            .overflow_hidden()
            .child(
                div()
                    .h(u(76.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(u(12.))
                    .pl(u(8.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(raven_mark(34.))
                    .child(
                        div()
                            .text_size(u(22.))
                            .font_weight(FontWeight::BLACK)
                            .italic()
                            .text_color(p.text)
                            .opacity(1.0 - rail)
                            .whitespace_nowrap()
                            .child("RAVEN"),
                    ),
            )
            .child(div().h(u(36. * (1.0 - rail))).overflow_hidden().px(u(12.)).pt(u(10.)).opacity(1.0 - rail).child(kit::label("Menu", cx)))
            .child(div().flex().flex_col().gap(u(4.)).children(cats))
            .child(div().flex_1())
            .child(
                div()
                    .id("quit")
                    .relative()
                    .flex()
                    .items_center()
                    .gap(u(14.))
                    .h(u(48.))
                    .px(u(14.))
                    .rounded(u(14.))
                    .text_size(u(15.))
                    .text_color(p.dim)
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(p.bad, 0.14)).text_color(p.bad))
                    .on_click(|_, _, _| backend::cmd(serde_json::json!({"cmd": "quit"})))
                    .child(icon("power", 19.))
                    .child(div().flex_1().whitespace_nowrap().opacity(1.0 - rail).child("Quit"))
                    .when(rail > 0.5, |d| d.tip_at("Quit", true)),
            );

        // ---- top bar ----
        let preset = (item == "display")
            .then(|| s["selected"].as_i64().filter(|&i| i >= 0).and_then(|i| s["presets"][i as usize]["name"].as_str().map(String::from)))
            .flatten();
        let search_focused = self.search.read(cx).is_focused(window);
        let xh_on = s["xh"]["on"] == true;
        let active = s["active"] == true;
        let ok = s["ok"] == true;
        let pill = |id: &'static str, label: &'static str, on: bool, warn: bool, tip: &'static str, cmd: Value| {
            let dot = if warn { p.warn } else if on { p.acc } else { p.mute };
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(u(9.))
                .h(u(36.))
                .px(u(14.))
                .rounded(u(12.))
                .bg(p.panel)
                .text_size(u(13.))
                .text_color(if warn { p.warn } else if on { p.acc2 } else { p.dim })
                .cursor_pointer()
                .hover(|s| s.bg(p.raise))
                .on_click(move |_, _, _| backend::cmd(cmd.clone()))
                .child(div().size(u(7.)).rounded_full().bg(dot).when(on && !warn, |d| d.shadow(vec![kit::glow(p.acc, 9.)])))
                .child(label)
                .tip(tip)
        };
        let wc = |id: &'static str, area: WindowControlArea, ic: &'static str, close: bool| {
            let g: SharedString = format!("wc:{id}").into();
            div()
                .id(id)
                .group(g.clone())
                .w(u(50.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(area)
                .child(
                    div()
                        .w(u(38.))
                        .h(u(30.))
                        .rounded(u(9.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(p.dim)
                        .group_hover(g, move |s| if close { s.bg(rgb(0xe0433a)).text_color(rgb(0xffffff)) } else { s.bg(p.panel).text_color(p.text) })
                        .child(kit::icon_stroke(ic, 14., 1.5)),
                )
        };
        let top = div()
            .h(u(76.))
            .flex_none()
            .flex()
            .items_center()
            .gap(u(12.))
            .pl(u(20.))
            .child(kit::icon_btn("rail", "sidebar", if prefs.rail { "Expand menu (Ctrl+B)" } else { "Collapse menu (Ctrl+B)" }, false, |_, _, cx| Prefs::update(cx, |p| p.rail = !p.rail), cx).size(u(36.)).rounded(u(11.)))
            .child(
                div()
                    .id("search")
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .w(u(260.))
                    .h(u(44.))
                    .pl(u(16.))
                    .pr(u(12.))
                    .rounded(u(14.))
                    .bg(p.panel)
                    .border_1()
                    .border_color(if search_focused { alpha(p.acc, 0.67) } else { alpha(p.acc, 0.0) })
                    .text_color(if search_focused { p.soft } else { p.dim })
                    .text_size(u(14.))
                    .on_click({ let s = self.search.clone(); move |_, w, cx| TextInput::focus(&s, w, cx) })
                    .child(icon("search", 17.))
                    .child(div().flex_1().min_w_0().text_color(p.text).child(self.search.clone()))
                    .child(if q {
                        div()
                            .id("clear")
                            .size(u(22.))
                            .rounded(u(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(p.hover).text_color(p.text))
                            .on_click({ let s = self.search.clone(); move |_, _, cx| s.update(cx, |i, cx| i.set_text("", cx)) })
                            .child(icon("x", 14.))
                            .into_any_element()
                    } else {
                        div().text_size(u(11.)).text_color(p.mute).px(u(6.)).py(u(3.)).rounded(u(6.)).bg(p.raise).child("Ctrl F").into_any_element()
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .pl(u(6.))
                    .text_size(u(15.))
                    .text_color(p.dim)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .window_control_area(WindowControlArea::Drag)
                    .child(div().size(u(30.)).flex_none().rounded(u(10.)).bg(p.panel).text_color(p.acc2).flex().items_center().justify_center().child(icon(cat.icon, 16.)))
                    .child(cat.name)
                    .child(icon("arrow", 15.))
                    .child(div().text_color(if preset.is_some() { p.dim } else { p.text }).child(item_name))
                    .when_some(preset, |d, name| d.child(icon("arrow", 15.)).child(div().text_color(p.acc2).child(name))),
            )
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .when(aside.is_some(), |d| {
                d.child(
                    kit::icon_btn("aside", "panel", if prefs.no_aside { "Show side panel" } else { "Hide side panel" }, false, |_, _, cx| Prefs::update(cx, |p| p.no_aside = !p.no_aside), cx)
                        .size(u(36.))
                        .rounded(u(11.))
                        .when(!prefs.no_aside, |d| d.text_color(p.acc2)),
                )
            })
            .child(pill("pill-xh", "Crosshair", xh_on, false, "Ctrl+Alt+C", serde_json::json!({"cmd": "xh", "k": "on", "v": !xh_on})))
            .child(pill("pill-filter", "Filter", active, active && !ok, "Ctrl+Alt+N", serde_json::json!({"cmd": "active", "on": !active})))
            .child(
                div()
                    .flex()
                    .h_full()
                    .ml(u(6.))
                    .child(wc("wc-min", WindowControlArea::Min, "min", false))
                    .child(wc("wc-max", WindowControlArea::Max, "max", false))
                    .child(wc("wc-close", WindowControlArea::Close, "x", true)),
            );

        // ---- list column ----
        let list: Option<gpui::AnyElement> = (!tabs).then(|| {
            let frame = div().w(u(264.)).flex_none().h_full().bg(p.panel).rounded(u(18.)).flex().flex_col().overflow_hidden();
            if q {
                let hits = self.hits(cx);
                let n = hits.len();
                let head = if n == 0 { "No results".to_string() } else { format!("{n} result{}", if n > 1 { "s" } else { "" }) };
                frame
                    .child(div().pt(u(18.)).pb(u(10.)).pl(u(20.)).pr(u(18.)).child(kit::label(head, cx)))
                    .child(
                        div().id("hits").flex_1().overflow_y_scroll().px(u(10.)).pb(u(12.)).children(hits.into_iter().enumerate().map(|(i, h)| {
                            let (label, path) = (h.label.clone(), h.path.clone());
                            let h = std::cell::RefCell::new(Some(h));
                            div()
                                .id(("hit", i))
                                .flex()
                                .items_center()
                                .gap(u(12.))
                                .min_h(u(46.))
                                .px(u(12.))
                                .py(u(8.))
                                .rounded(u(12.))
                                .text_color(p.dim)
                                .text_size(u(14.5))
                                .cursor_pointer()
                                .hover(|s| s.bg(p.row_hover).text_color(p.text))
                                .on_click(cx.listener(move |this, _, _, cx| { if let Some(h) = h.borrow_mut().take() { this.pick(h, cx); } }))
                                .child(div().flex_1().min_w_0().flex().flex_col().child(label).child(div().text_size(u(11.5)).text_color(p.mute).child(path)))
                                .child(icon("chev", 15.).text_color(p.mute))
                        })),
                    )
                    .into_any_element()
            } else if let Some(l) = &sec.list {
                frame.child(l.clone()).into_any_element()
            } else {
                frame
                    .child(div().pt(u(18.)).pb(u(10.)).pl(u(20.)).pr(u(18.)).child(kit::label(cat.name, cx)))
                    .child(div().flex_1().px(u(10.)).pb(u(12.)).children(cat.items.iter().map(|&(id, name, ic, _)| {
                        let on = id == item;
                        div()
                            .id(SharedString::from(format!("it:{id}")))
                            .relative()
                            .flex()
                            .items_center()
                            .gap(u(12.))
                            .min_h(u(46.))
                            .px(u(12.))
                            .py(u(8.))
                            .rounded(u(12.))
                            .text_size(u(14.5))
                            .text_color(if on { p.text } else { p.dim })
                            .when(on, |d| d.bg(p.hover).font_weight(FontWeight::SEMIBOLD))
                            .when(!on, |d| d.hover(|s| s.bg(p.row_hover).text_color(p.text)))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| go(id, None, cx))
                            .when(on, |d| d.child(div().absolute().left_0().top(u(12.)).bottom(u(12.)).w(u(3.)).rounded(u(3.)).bg(p.acc).shadow(vec![kit::glow(p.acc, 10.)])))
                            .child(
                                div()
                                    .size(u(32.))
                                    .rounded(u(10.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(if on { alpha(p.acc, 0.16) } else { p.raise })
                                    .text_color(if on { p.acc2 } else { p.dim })
                                    .child(icon(ic, 16.)),
                            )
                            .child(div().flex_1().child(name))
                    })))
                    .into_any_element()
            }
        });

        // ---- content ----
        let content = div()
            .id("content")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .pr(u(4.))
            .when(tabs, |d| {
                let opts: Vec<(&str, &str, Option<&str>)> = cat.items.iter().map(|i| (i.0, i.1, Some(i.2))).collect();
                d.child(div().mb(u(22.)).child(kit::seg("xh-tabs", &item, &opts, true, |v, _, cx| go(v, None, cx), window, cx)))
            })
            .child(
                div()
                    .opacity(view_a)
                    .mt(u(8.0 * (1.0 - view_a)))
                    .child(
                        div()
                            .pt(u(6.))
                            .px(u(4.))
                            .pb(u(if tabs { 8. } else { 18. }))
                            .child(div().text_size(u(24.)).font_weight(FontWeight::BOLD).text_color(p.text).child(item_name))
                            .child(div().mt(u(4.)).text_size(u(13.5)).text_color(p.dim).child(blurb)),
                    )
                    .child(sec.page.clone()),
            );

        // ---- aside ----
        let aside_el = aside.map(|a| {
            div()
                .w(u(320. * (1.0 - hide)))
                .ml(u(-16. * hide))
                .flex_none()
                .h_full()
                .bg(p.panel)
                .rounded(u(18.))
                .overflow_hidden()
                .opacity(1.0 - hide)
                .child(div().id("aside").w(u(320.)).h_full().p(u(20.)).overflow_y_scroll().child(a))
        });

        let _ = FontStyle::Normal;
        let modal = settings::modal(window, cx);
        div()
            .size_full()
            .relative()
            .flex()
            .bg(p.bg)
            .text_color(p.text)
            .font_family("Segoe UI Variable Text")
            .key_context("Raven")
            .on_action(cx.listener(|this, _: &FocusSearch, w, cx| TextInput::focus(&this.search.clone(), w, cx)))
            .on_action(|_: &ToggleRail, _, cx| Prefs::update(cx, |p| p.rail = !p.rail))
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(top)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .gap(u(16.))
                            .px(u(20.))
                            .pb(u(20.))
                            .children(list)
                            .child(content)
                            .children(aside_el),
                    ),
            )
            .children(modal)
    }
}

// ---------- startup ----------

pub fn open_main(cx: &mut App) {
    if let Some(w) = cx.windows().into_iter().next() {
        let _ = w.update(cx, |_, window, _| window.activate_window());
        return;
    }
    let bounds = Bounds::centered(None, gpui::size(px(1320.), px(860.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some("Raven".into()), appears_transparent: true, traffic_light_position: None }),
            window_min_size: Some(gpui::size(px(1040.), px(640.))),
            ..Default::default()
        },
        |window, cx| {
            window.on_window_should_close(cx, |_, _| {
                if std::env::var("RAVEN_UI_ONLY").is_err() && !backend::core().keep_running { backend::post(Msg::Quit); }
                true
            });
            cx.new(|cx| Raven::new(window, cx))
        },
    )
    .detach();
}

pub fn run() {
    gpui_platform::application().run(|cx: &mut App| {
        let mut prefs = Prefs::load();
        // Dev switch: open on a given page without saving it.
        if let Ok(i) = std::env::var("RAVEN_ITEM") { prefs.item = i; }
        cx.set_global(Palette::new(&prefs));
        cx.set_global(prefs);
        cx.set_global(Tweens::default());
        cx.set_global(Flash::default());
        cx.set_global(Updates::default());
        cx.set_global(Store { s: backend::core().state() });
        cx.set_quit_mode(gpui::QuitMode::Explicit);
        input::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("ctrl-f", FocusSearch, Some("Raven")), KeyBinding::new("ctrl-b", ToggleRail, Some("Raven"))]);

        let rx = backend::bus();
        // Dev switch: UI only, so a second copy doesn't fight the real Raven over gamma, overlay and hotkeys.
        let ui_only = std::env::var("RAVEN_UI_ONLY").is_ok();
        if !ui_only {
            backend::start();
            crate::platform::init(cx);
            crate::updater::check(false, cx);
        }
        cx.spawn(async move |cx| {
            while let Ok(m) = rx.recv().await {
                let quit = matches!(m, Msg::Quit);
                let _ = cx.update(|cx| match m {
                    Msg::Changed => Store::refresh(cx),
                    Msg::Redraw => backend::redraw_now(),
                    Msg::OnTop => backend::keep_overlay_on_top(),
                    Msg::Toast(t) => crate::toast::show(&t),
                    Msg::ToastHide(n) => crate::toast::hide(n),
                    Msg::Show => open_main(cx),
                    Msg::Quit => {
                        backend::shutdown();
                        cx.quit();
                    }
                });
                if quit { break; }
            }
        })
        .detach();

        let hidden = std::env::args().any(|a| a == "--autostart") && backend::core().start_hidden;
        if !hidden { open_main(cx); }
        cx.activate(true);
    });
}
