//! Display section: filter sliders, the preset list and the output curve aside (Display.tsx).

use super::input::{InputEvent, TextInput};
use super::kit::{self, appear, glow, icon, icon_stroke, tween, Btn, Tooltipped};
use super::theme::{alpha, mix, rgb, u, Palette};
use super::{Hit, Section, Store};
use crate::backend::{self, core};
use gpui::{
    canvas, div, linear_color_stop, linear_gradient, point, prelude::*, px, AnyElement, App, BoxShadow, ClipboardItem,
    Context, ElementId, Entity, FontWeight, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, PromptLevel, Rgba,
    SharedString, StrokeOptions, Task, Window,
};
use serde_json::{json, Value};
use std::time::Duration;

/// (name, colour; None = accent)
const SLIDERS: &[(&str, Option<u32>)] = &[
    ("Brightness", None), ("Contrast", None), ("Exposure", None), ("Gamma", None),
    ("Shadows", None), ("Highlights", None), ("Blacks", None), ("Whites", None),
    ("Temperature", None), ("Tint", None),
    ("Red", Some(0xef5b5b)), ("Green", Some(0x58d17a)), ("Blue", Some(0x5b8ff0)), ("Dark Lift", None),
    ("Vibrance", Some(0xc86bff)),
];

const GROUPS: &[(&str, &[usize], &str)] = &[
    ("Basic", &[0, 1, 2, 3], "sun"),
    ("Visibility", &[13, 14, 4, 5, 6, 7], "eye"),
    ("White balance", &[8, 9], "temp"),
    ("RGB channels", &[10, 11, 12], "rgb"),
];

fn hint(i: usize) -> Option<&'static str> {
    match i {
        13 => Some("Lifts near-black detail without greying out true black"),
        14 => Some("Stronger colours so players stand out. NVIDIA driver setting"),
        4 => Some("Brighten the darker half of the image"),
        5 => Some("Pull back bright areas so they don't wash out"),
        6 => Some("Raise the black floor"),
        7 => Some("Lower the white ceiling"),
        _ => None,
    }
}

const CURVE_COLORS: [u32; 3] = [0xef5b5b, 0x58d17a, 0x5b8ff0];

pub fn init(window: &mut Window, cx: &mut App) -> Section {
    Section {
        page: cx.new(|_| Page).into(),
        aside: Some(cx.new(|_| Aside).into()),
        list: Some(cx.new(|cx| List::new(window, cx)).into()),
    }
}

pub fn hits(s: &Value, out: &mut Vec<Hit>) {
    for (g, idx, _) in GROUPS {
        for &i in *idx {
            out.push(Hit { label: SLIDERS[i].0.into(), path: format!("Display › {g}"), item: "display", target: Some(format!("s-{i}")), run: None });
        }
    }
    for (i, p) in presets(s).into_iter().enumerate() {
        out.push(Hit { label: p.1, path: format!("Preset › {}", p.0), item: "display", target: None, run: Some(json!({"cmd": "select", "index": i})) });
    }
}

/// (cat, name) of every preset, in order.
fn presets(s: &Value) -> Vec<(String, String)> {
    s["presets"].as_array().map_or(vec![], |a| {
        a.iter().map(|p| (p["cat"].as_str().unwrap_or("").to_string(), p["name"].as_str().unwrap_or("").to_string())).collect()
    })
}

fn selected(s: &Value) -> Option<usize> {
    s["selected"].as_i64().filter(|&i| i >= 0).map(|i| i as usize)
}

// ---------- page ----------

struct Page;

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = Store::get(cx).clone();
        let p = Palette::get(cx);
        let vibrance = s["vibrance"] == true;
        let mut panels: Vec<AnyElement> = vec![];
        for &(title, idx, ic) in GROUPS {
            let idx: Vec<usize> = idx.iter().copied().filter(|&i| i != 14 || vibrance).collect();
            let reset = kit::icon_btn(format!("reset:{title}"), "reset", "Reset section", false, {
                let idx = idx.clone();
                move |_, _, _| backend::cmd(json!({"cmd": "reset", "idx": idx}))
            }, cx);
            let mut rows = vec![];
            for (k, &i) in idx.iter().enumerate() {
                let (name, color) = SLIDERS[i];
                let vib = i == 14;
                let mut o = kit::SliderOpts::new(if vib { 0.0 } else { -1.0 }, 1.0, 0.01);
                o.zero = 0.0;
                o.color = color.map(rgb);
                o.format = if vib { |v| format!("{}%", (50.0 + v * 50.0).round()) } else { |v| format!("{}{v:.2}", if v > 0.0 { "+" } else { "" }) };
                let value = s["vals"][i].as_f64().unwrap_or(0.0);
                rows.push(kit::slider_row(
                    format!("s-{i}"),
                    name,
                    hint(i).map(SharedString::from),
                    value,
                    o,
                    k + 1 == idx.len(),
                    move |v, _, _| backend::cmd(json!({"cmd": "set", "i": i, "v": if v.abs() < 0.03 { 0.0 } else { v }})),
                    Some(std::rc::Rc::new(move |_, _| backend::cmd(json!({"cmd": "set", "i": i, "v": 0.0})))),
                    window,
                    cx,
                ));
            }
            panels.push(kit::panel(title, title, Some(ic), Some(reset.into_any_element()), window, cx).child(kit::rows(cx).children(rows)).into_any_element());
        }
        div()
            .children(panels)
            .child(
                div()
                    .px(u(6.))
                    .pb(u(10.))
                    .text_size(u(12.5))
                    .text_color(p.mute)
                    .child("Double-click a slider to reset it. Ctrl+Alt+↑/↓ nudges gamma in game."),
            )
    }
}

// ---------- preset list ----------

#[derive(Clone, Copy, PartialEq)]
enum Form {
    None,
    Save,
    Import,
}

struct List {
    form: Form,
    cat: Entity<TextInput>,
    name: Entity<TextInput>,
    code: Entity<TextInput>,
    msg: String,
    msg_timer: Option<Task<()>>,
}

/// Text field that keeps at most `max` characters (the 1.x maxLength).
fn limited(placeholder: &str, max: usize, cx: &mut Context<List>) -> Entity<TextInput> {
    let input = cx.new(|cx| TextInput::new(cx, placeholder.to_string()));
    cx.subscribe(&input, move |this, input, e, cx| match e {
        InputEvent::Changed => {
            let t = input.read(cx).text();
            if t.chars().count() > max {
                let cut: String = t.chars().take(max).collect();
                input.update(cx, |i, cx| i.set_text(cut, cx));
            }
            cx.notify();
        }
        InputEvent::Enter => this.save(cx),
        InputEvent::Escape => this.close(cx),
    })
    .detach();
    input
}

impl List {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let cat = limited("Game, e.g. ARMO", 30, cx);
        let name = limited("Preset name", 40, cx);
        let code = cx.new(|cx| TextInput::new(cx, "Paste a preset code, e.g. 4a7k-b29x-…"));
        cx.subscribe(&code, |this, _, e, cx| match e {
            InputEvent::Changed => cx.notify(),
            InputEvent::Enter => this.import(cx),
            InputEvent::Escape => this.close(cx),
        })
        .detach();
        List { form: Form::None, cat, name, code, msg: String::new(), msg_timer: None }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.form = Form::None;
        cx.notify();
    }

    fn set_msg(&mut self, text: String, cx: &mut Context<Self>) {
        self.msg = text;
        self.msg_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |this, cx| {
                this.msg.clear();
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn toggle(&mut self, f: Form, window: &mut Window, cx: &mut Context<Self>) {
        if self.form == f { return self.close(cx); }
        if f == Form::Save {
            let s = Store::get(cx);
            let cur = selected(s).and_then(|i| presets(s).get(i).cloned());
            let (cat, name) = cur.unwrap_or(("General".into(), String::new()));
            self.cat.update(cx, |i, cx| i.set_text(cat, cx));
            self.name.update(cx, |i, cx| i.set_text(name, cx));
        }
        self.code.update(cx, |i, cx| i.set_text("", cx));
        self.form = f;
        TextInput::focus(if f == Form::Save { &self.name } else { &self.code }, window, cx);
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let name = self.name.read(cx).text().to_string();
        if name.trim().is_empty() { return; }
        let cat = self.cat.read(cx).text().to_string();
        backend::cmd(json!({"cmd": "save", "cat": cat, "name": name}));
        self.close(cx);
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let code = self.code.read(cx).text().to_string();
        if code.trim().is_empty() { return; }
        let r = core().import(&code);
        match r {
            Ok(n) => {
                self.set_msg(format!("Imported {n} preset{}", if n == 1 { "" } else { "s" }), cx);
                self.form = Form::None;
            }
            Err(e) => self.set_msg(e, cx),
        }
        Store::refresh(cx);
    }

    fn share(&mut self, cat: &str, cx: &mut Context<Self>) {
        let text = core().export(cat);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.set_msg(format!("Copied the {cat} code. Send it to a friend"), cx);
    }
}

impl Render for List {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(cx);
        let s = Store::get(cx).clone();
        let all = presets(&s);
        let sel = selected(&s);
        let modified = s["modified"] == true;
        let cur_cat = sel.and_then(|i| all.get(i)).or(all.first()).map(|c| c.0.clone());

        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .pt(u(18.))
            .pb(u(6.))
            .pl(u(20.))
            .pr(u(18.))
            .child(kit::label("Presets", cx));

        let share_cat = cur_cat.clone().unwrap_or_else(|| "General".into());
        let tools = div()
            .flex()
            .items_center()
            .gap(u(2.))
            .px(u(10.))
            .pb(u(8.))
            .child(super::layers::ghost("pr-save", if self.form == Form::Save { "x" } else { "bookmark" }, "Save", "Save the current settings as a preset", true, cx.listener(|this, _, w, cx| this.toggle(Form::Save, w, cx)), cx))
            .child(super::layers::ghost("pr-share", "share", "Share", &format!("Copy a code for your {share_cat} presets"), true, cx.listener(move |this, _, _, cx| this.share(&share_cat, cx)), cx))
            .child(super::layers::ghost("pr-import", if self.form == Form::Import { "x" } else { "download" }, "Import", "Add presets from a code", true, cx.listener(|this, _, w, cx| this.toggle(Form::Import, w, cx)), cx));

        let form = match self.form {
            Form::None => None,
            Form::Import => {
                let empty = self.code.read(cx).text().trim().is_empty();
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(u(8.))
                        .px(u(14.))
                        .pb(u(12.))
                        .child(kit::field(&self.code, true, window, cx))
                        .child(
                            kit::button("pr-import-go", "Import presets", Btn::Solid, None, cx.listener(|this, _, _, cx| this.import(cx)), cx)
                                .when(empty, |d| d.opacity(0.5).cursor_default()),
                        ),
                )
            }
            Form::Save => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(u(8.))
                    .px(u(14.))
                    .pb(u(12.))
                    .child(kit::field(&self.cat, false, window, cx))
                    .child(kit::field(&self.name, false, window, cx))
                    .child(kit::button("pr-save-go", "Save preset", Btn::Solid, None, cx.listener(|this, _, _, cx| this.save(cx)), cx)),
            ),
        };

        let mut body: Vec<AnyElement> = vec![];
        let (mut last, mut n) = (None::<String>, 0);
        for (i, (cat, name)) in all.iter().enumerate() {
            if last.as_ref() != Some(cat) {
                last = Some(cat.clone());
                n = 0;
                let cur = cur_cat.as_ref() == Some(cat);
                let g = SharedString::from(format!("pg:{i}"));
                let c = cat.clone();
                body.push(
                    div()
                        .id(ElementId::Name(g.clone()))
                        .group(g.clone())
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt(u(14.))
                        .px(u(12.))
                        .pb(u(6.))
                        .text_size(u(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if cur { p.acc2 } else { p.mute })
                        .child(cat.to_uppercase())
                        .child(
                            div()
                                .id(ElementId::Name(format!("pg-share:{i}").into()))
                                .size(u(24.))
                                .rounded(u(7.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(p.dim)
                                .opacity(0.)
                                .group_hover(g, |s| s.opacity(1.))
                                .cursor_pointer()
                                .hover(|s| s.bg(p.hover).text_color(p.acc2))
                                .on_click(cx.listener(move |this, _, _, cx| this.share(&c, cx)))
                                .child(icon("share", 13.))
                                .tip(format!("Copy a code to share your {cat} presets")),
                        )
                        .into_any_element(),
                );
            }
            n += 1;
            let on = sel == Some(i);
            let edited = on && modified;
            let key = if cur_cat.as_ref() == Some(cat) && n <= 9 { n.to_string() } else { String::new() };
            let g = SharedString::from(format!("pi:{i}"));
            let bar = if on { appear(format!("pi-bar:{i}:"), 300.0, window, cx) } else { 0.0 };
            if !on { kit::reset_appear(&format!("pi-bar:{i}:"), cx); }
            let (c2, n2) = (cat.clone(), name.clone());
            let n3 = name.clone();
            body.push(
                div()
                    .id(ElementId::Name(g.clone()))
                    .group(g.clone())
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
                    .on_click(move |_, _, _| backend::cmd(json!({"cmd": "select", "index": i})))
                    .when(on, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(u(12. + 11. * (1. - bar)))
                                .bottom(u(12. + 11. * (1. - bar)))
                                .w(u(3.))
                                .rounded(u(3.))
                                .bg(p.acc)
                                .opacity(bar)
                                .shadow(vec![glow(p.acc, 10.)]),
                        )
                    })
                    .child(div().w(u(14.)).flex_none().text_size(u(11.)).font_weight(FontWeight::NORMAL).text_color(if on { p.acc2 } else { p.mute }).child(key))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(name.clone())
                            .when(edited, |d| d.child(div().text_size(u(11.5)).font_weight(FontWeight::NORMAL).text_color(p.acc2).child("edited"))),
                    )
                    .when(edited, |d| {
                        d.child(
                            div()
                                .id(ElementId::Name(format!("pi-save:{i}").into()))
                                .flex_none()
                                .px(u(12.))
                                .py(u(5.))
                                .rounded(u(8.))
                                .bg(p.acc)
                                .text_color(rgb(0xffffff))
                                .text_size(u(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .shadow(vec![BoxShadow { color: alpha(p.acc, 0.31).into(), offset: point(px(0.), px(4.)), blur_radius: px(14.), spread_radius: px(0.), inset: false }])
                                .cursor_pointer()
                                .hover(|s| s.bg(p.acc2))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    backend::cmd(json!({"cmd": "save", "cat": c2, "name": n2}));
                                    this.set_msg(format!("Saved {n2}"), cx);
                                }))
                                .child("Save")
                                .tip(format!("Save changes to \"{name}\"")),
                        )
                    })
                    .child(
                        div()
                            .id(ElementId::Name(format!("pi-del:{i}").into()))
                            .flex_none()
                            .size(u(26.))
                            .rounded(u(8.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(p.dim)
                            .opacity(0.)
                            .group_hover(g, |s| s.opacity(1.))
                            .hover(|s| s.bg(alpha(p.bad, 0.12)).text_color(p.bad))
                            .on_click(move |_, w, cx| {
                                cx.stop_propagation();
                                let answer = w.prompt(PromptLevel::Warning, &format!("Delete preset \"{n3}\"?"), None, &["OK", "Cancel"], cx);
                                w.spawn(cx, async move |_| {
                                    if answer.await == Ok(0) { backend::cmd(json!({"cmd": "delete", "index": i})); }
                                })
                                .detach();
                            })
                            .child(icon("trash", 14.))
                            .tip("Delete preset"),
                    )
                    .into_any_element(),
            );
        }

        div()
            .flex_1()
            .min_h_0()
            .h_full()
            .flex()
            .flex_col()
            .child(head)
            .child(tools)
            .when(!self.msg.is_empty(), |d| d.child(div().mx(u(14.)).mb(u(10.)).child(kit::msg("presets", self.msg.clone(), window, cx))))
            .children(form)
            .child(div().id("preset-body").flex_1().min_h_0().overflow_y_scroll().px(u(10.)).pb(u(12.)).children(body))
    }
}

// ---------- aside ----------

struct Aside;

impl Render for Aside {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(cx);
        let s = Store::get(cx).clone();
        let active = s["active"] == true;
        let warn = active && s["ok"] != true;
        let t = tween("display:power", if active { 1.0 } else { 0.0 }, 180.0, window, cx);
        let white = rgb(0xffffff);

        let hero = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(u(12.))
            .p(u(16.))
            .rounded(u(16.))
            .overflow_hidden()
            .map(|d| if active {
                d.bg(linear_gradient(135., linear_color_stop(mix(p.raise, p.acc, 0.22), 0.), linear_color_stop(mix(p.raise, p.acc, 0.06), 0.6)))
            } else {
                d.bg(p.raise)
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(u(2.))
                    .min_w_0()
                    .child(div().text_size(u(15.)).font_weight(FontWeight::BOLD).text_color(p.text).child("Display filter"))
                    .child(
                        div()
                            .text_size(u(12.5))
                            .text_color(if warn { p.warn } else if active { p.acc2 } else { p.dim })
                            .child(match s["status"].as_str().unwrap_or("") { "" if active => "On".to_string(), "" => "Off".to_string(), t => t.to_string() }),
                    ),
            )
            .child(
                div()
                    .id("big-power")
                    .flex_none()
                    .size(u(46.))
                    .rounded(u(14.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(mix(p.bg, p.acc, t))
                    .text_color(mix(p.dim, white, t))
                    .when(t > 0.01, |d| d.shadow(vec![BoxShadow { color: alpha(p.acc, 0.44 * t).into(), offset: point(px(0.), px(8.)), blur_radius: px(26.), spread_radius: px(0.), inset: false }]))
                    .when(!active, |d| d.hover(|s| s.text_color(p.text)))
                    .cursor_pointer()
                    .on_click(move |_, _, _| backend::cmd(json!({"cmd": "active", "on": !active})))
                    .child(icon_stroke("power", 20., 2.4))
                    .tip("Ctrl+Alt+N"),
            );

        let curve: Vec<Vec<f32>> = (0..3)
            .map(|c| s["curve"][c].as_array().map_or(vec![], |a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect()))
            .collect();
        let graph = div().w_full().aspect_ratio(1.).rounded(u(14.)).bg(p.bg).child(
            canvas(|_, _, _| {}, move |b, _, window, _| paint_curve(b, &curve, window)).size_full(),
        );

        let legend = div().flex().gap(u(14.)).text_size(u(12.)).text_color(p.dim).children(["Red", "Green", "Blue"].into_iter().zip(CURVE_COLORS).map(|(name, c)| {
            div().flex().items_center().child(div().size(u(8.)).rounded_full().mr(u(6.)).bg(rgb(c))).child(name)
        }));

        let mut issues: Vec<String> = vec![];
        let mut fails = crate::platform::hotkey_fails();
        for f in s["hotkeyFails"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
            if !fails.iter().any(|x| x == f) { fails.push(f.to_string()); }
        }
        if !fails.is_empty() {
            issues.push(format!("Another app is using these hotkeys, so they won't work: {}. Close that app and restart Raven.", fails.join(", ")));
        }
        if s["vibrance"] != true && s["vals"][14].as_f64().is_some_and(|v| v != 0.0) {
            issues.push("This preset uses Vibrance, which needs an NVIDIA graphics card. Everything else still works.".into());
        }
        let hdr = s["hdr"] == true;
        if hdr {
            issues.push("Windows HDR is on, so the display filter can't change the picture. Turn HDR off in Windows display settings (Settings > System > Display > HDR).".into());
        }
        let blocked = active && s["ok"] != true;
        let unlock = if s["gammaUnlocked"] == true && blocked {
            div()
                .p(u(14.))
                .rounded(u(14.))
                .bg(p.raise)
                .flex()
                .flex_col()
                .gap(u(10.))
                .text_size(u(12.5))
                .text_color(p.dim)
                .line_height(gpui::relative(1.55))
                .child("Full range is unlocked, but Windows only applies it after a restart. Restart your PC, or sign out and back in, then reselect your preset.")
                .child(kit::button("restart", "Restart now", Btn::Accent, None, |_, _, _| backend::cmd(json!({"cmd": "restart"})), cx))
        } else if s["gammaUnlocked"] == true {
            div()
                .flex()
                .items_center()
                .gap(u(8.))
                .text_size(u(12.5))
                .text_color(p.dim)
                .child(icon("check", 14.).text_color(p.acc2))
                .child("Full gamma range unlocked")
        } else {
            div()
                .p(u(14.))
                .rounded(u(14.))
                .bg(p.raise)
                .flex()
                .flex_col()
                .gap(u(10.))
                .child(
                    div()
                        .text_size(u(12.5))
                        .text_color(p.dim)
                        .line_height(gpui::relative(1.55))
                        .child("Curve too strong and Windows refuses it? Unlock the full range once. Needs admin, then sign out or restart."),
                )
                .child(kit::button("unlock", "Unlock full gamma range", Btn::Accent, None, |_, _, _| backend::cmd(json!({"cmd": "unlock"})), cx))
        };

        div()
            .flex()
            .flex_col()
            .gap(u(12.))
            .child(hero)
            .child(div().mt(u(6.)).child(kit::label("Output curve", cx)))
            .child(graph)
            .child(legend)
            .child(unlock)
            .children((!issues.is_empty()).then(|| {
                div()
                    .p(u(14.))
                    .rounded(u(14.))
                    .bg(p.raise)
                    .flex()
                    .flex_col()
                    .gap(u(8.))
                    .text_size(u(12.5))
                    .text_color(p.dim)
                    .line_height(gpui::relative(1.55))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child("Heads up"))
                    .children(issues)
                    .children(hdr.then(|| {
                        kit::button("hdr-settings", "Open display settings", Btn::Plain, None, |_, _, _| {
                            use std::os::windows::process::CommandExt;
                            let _ = std::process::Command::new("cmd").args(["/C", "start", "ms-settings:display"]).creation_flags(0x0800_0000).spawn();
                        }, cx)
                    }))
            }))
    }
}

/// The 1.x 520 px canvas, scaled to the box: grid, dashed identity line, one line per channel.
fn paint_curve(b: gpui::Bounds<Pixels>, curve: &[Vec<f32>], window: &mut Window) {
    let n = b.size.width / px(1.);
    let k = n / 520.0;
    let pad = 18.0 * k;
    let w = n - pad * 2.0;
    let at = |x: f32, y: f32| point(b.origin.x + px(x), b.origin.y + px(y));
    let stroke = |width: f32, line_cap: LineCap| {
        PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions { line_width: width, line_join: LineJoin::Round, line_cap, ..Default::default() }))
    };

    let mut grid = stroke(k.max(1.0), LineCap::Butt);
    for i in 0..=4 {
        let q = pad + i as f32 * w / 4.0;
        grid.move_to(at(q, pad));
        grid.line_to(at(q, n - pad));
        grid.move_to(at(pad, q));
        grid.line_to(at(n - pad, q));
    }
    if let Ok(path) = grid.build() { window.paint_path(path, rgb(0x24242d)); }

    let mut diag = stroke(k.max(1.0), LineCap::Butt).dash_array(&[px(6.0 * k), px(6.0 * k)]);
    diag.move_to(at(pad, n - pad));
    diag.line_to(at(n - pad, pad));
    if let Ok(path) = diag.build() { window.paint_path(path, rgb(0x3a3a48)); }

    // 1.x drew with additive blending, so where channels overlap the line turns white. Colour each run
    // of segments by the channels that share it.
    let lw = 4.0 * k;
    let y = |ch: usize, i: usize| curve.get(ch).and_then(|p| p.get(i)).copied();
    for ch in 0..3 {
        let Some(pts) = curve.get(ch).filter(|p| p.len() > 1) else { continue };
        let x = |i: usize| pad + i as f32 / (pts.len() - 1) as f32 * w;
        let shared = |i: usize| -> [bool; 3] {
            std::array::from_fn(|o| match (y(o, i), y(o, i + 1)) {
                (Some(a), Some(b)) => ((a + b) - (pts[i] + pts[i + 1])).abs() * 0.5 * w < lw * 0.5,
                _ => false,
            })
        };
        let mut i = 0;
        while i + 1 < pts.len() {
            let set = shared(i);
            let mut j = i + 1;
            while j + 1 < pts.len() && shared(j) == set { j += 1; }
            let mut c = Rgba { r: 0., g: 0., b: 0., a: 1. };
            for (o, &on) in set.iter().enumerate() {
                if on {
                    let k = rgb(CURVE_COLORS[o]);
                    c = Rgba { r: (c.r + k.r * 0.8).min(1.), g: (c.g + k.g * 0.8).min(1.), b: (c.b + k.b * 0.8).min(1.), a: 1. };
                }
            }
            let mut line = stroke(lw, LineCap::Round);
            line.move_to(at(x(i), n - pad - pts[i] * w));
            for t in i + 1..=j { line.line_to(at(x(t), n - pad - pts[t] * w)); }
            if let Ok(path) = line.build() { window.paint_path(path, c); }
            i = j;
        }
    }
}
