//! Crosshair layers: the Designer tab and the layer list under the live preview.

use super::input::{InputEvent, TextInput};
use super::kit::{self, Btn, SliderOpts, Tooltipped};
use super::theme::{alpha, mix, rgb, u, Palette};
use super::xhair::{shot, Say, Says};
use super::Store;
use crate::backend::{self, core};
use crate::crosshair::{Kind, Layer, Xh};
use gpui::{
    canvas, div, img, prelude::*, px, AnyElement, App, ClickEvent, ClipboardItem, Context, Div, ElementId, Entity,
    FocusHandle, FontWeight, Global, KeyDownEvent, PathPromptOptions, Rgba, SharedString, Stateful, Window,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Designer controls: (row id, label, tab). The tab is the group shown in search results.
pub const ROWS: &[(&str, &str, &str)] = &[
    ("x-on", "Show crosshair", "General"), ("x-smooth", "Smooth edges", "General"),
    ("x-arms", "Arms", "Shape"), ("x-length", "Length", "Shape"), ("x-thickness", "Thickness", "Shape"), ("x-gap", "Gap", "Shape"), ("x-rotation", "Rotation", "Shape"),
    ("x-dotshape", "Dot shape", "Shape"), ("x-dotsize", "Dot size", "Shape"), ("x-radius", "Radius", "Shape"), ("x-cthick", "Circle thickness", "Shape"),
    ("x-image", "Image", "Shape"), ("x-scale", "Image scale", "Shape"),
    ("x-color", "Color", "Style"), ("x-opacity", "Opacity", "Style"), ("x-offx", "Layer offset X", "Style"), ("x-offy", "Layer offset Y", "Style"),
    ("x-outline", "Show outline", "Outline"), ("x-owidth", "Outline width", "Outline"), ("x-ocolor", "Outline color", "Outline"), ("x-oopacity", "Outline opacity", "Outline"),
    ("x-anim", "Animation", "Motion"), ("x-speed", "Animation speed", "Motion"), ("x-amount", "Animation amount", "Motion"),
];

const SWATCHES: &[&str] = &["#39ff88", "#a3d14a", "#2fe6e6", "#ffffff", "#ff3b3b", "#ffd23f", "#ff3bd2", "#7765ff"];
const KINDS: &[(&str, &str, &str)] = &[("lines", "Lines", "line"), ("dot", "Dot", "dot"), ("circle", "Circle", "ring"), ("image", "Image", "image")];
pub(super) const NO_SHARE: &str = " (image layers are not shared)";

// ---------- icons the shared kit doesn't have yet ----------

const PATHS: &[(&str, &str)] = &[
    ("undo", r#"<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>"#),
    ("redo", r#"<path d="m15 14 5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>"#),
    ("eye-off", r#"<path d="M3 3l18 18"/><path d="M10.6 5.1A10 10 0 0 1 12 5c6.4 0 10 7 10 7a17 17 0 0 1-3.2 4M6.5 6.6C3.7 8.4 2 12 2 12s3.6 7 10 7a9.700 9.700 0 0 0 4.100-.9"/><path d="M9.900 9.900a3 3 0 0 0 4.200 4.200"/>"#),
    ("copy", r#"<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/>"#),
    ("up", r#"<path d="m6 15 6-6 6 6"/>"#),
    ("down", r#"<path d="m6 9 6 6 6-6"/>"#),
    ("image", r#"<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="9" cy="10" r="1.5"/><path d="m21 16-5-5-9 9"/>"#),
];

static ICONS: LazyLock<Mutex<HashMap<&'static str, &'static [u8]>>> = LazyLock::new(Default::default);

fn ico(name: &str, size: f32) -> Div {
    let Some(&(key, body)) = PATHS.iter().find(|p| p.0 == name) else { return kit::icon(name, size) };
    let data = *ICONS.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_insert_with(|| {
        let s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#);
        Box::leak(s.into_bytes().into_boxed_slice())
    });
    let path: SharedString = format!("icon:x:{name}").into();
    div().flex_none().size(u(size)).child(
        canvas(|_, _, _| {}, move |bounds, _, window, cx| {
            let color = window.text_style().color;
            let _ = window.paint_svg(bounds, path.clone(), Some(data), gpui::TransformationMatrix::unit(), color, cx);
        })
        .size_full(),
    )
}

fn kind_icon(k: Kind) -> &'static str {
    match k { Kind::Lines => "line", Kind::Dot => "dot", Kind::Circle => "ring", Kind::Image => "image" }
}

// ---------- shared selection ----------

/// Which layer is being edited, which Designer tab is open, and whether the add menu is out.
#[derive(Default)]
struct Sel {
    id: Option<u32>,
    tab: SharedString,
    menu: bool,
}
impl Global for Sel {}

fn sel(cx: &mut App) -> &mut Sel {
    cx.default_global::<Sel>()
}

type Layers = Vec<(Layer, bool)>;

fn layers_of(s: &Value) -> Layers {
    s["xh"]["layers"].as_array().into_iter().flatten()
        .filter_map(|v| Some((serde_json::from_value::<Layer>(v.clone()).ok()?, v["hasImage"] == true)))
        .collect()
}

/// Index of the selected layer; the top one when the selection is gone.
fn current(layers: &Layers, cx: &App) -> Option<usize> {
    let id = cx.try_global::<Sel>().and_then(|s| s.id);
    id.and_then(|id| layers.iter().position(|l| l.0.id == id)).or(layers.len().checked_sub(1))
}

fn select(id: u32, cx: &mut App) {
    sel(cx).id = Some(id);
    cx.refresh_windows();
}

fn xset(k: &str, v: Value) {
    backend::cmd(json!({"cmd": "xh", "k": k, "v": v}));
}

fn lset(id: u32, k: &str, v: Value) {
    backend::cmd(json!({"cmd": "xlayer", "op": "set", "id": id, "k": k, "v": v}));
}

fn lop(op: &str, id: u32) {
    backend::cmd(json!({"cmd": "xlayer", "op": op, "id": id}));
}

fn pick_image(id: u32, cx: &mut App) {
    let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Choose a PNG".into()) });
    cx.spawn(async move |_| {
        if let Ok(Ok(Some(paths))) = rx.await
            && let Some(p) = paths.first()
        {
            backend::cmd(json!({"cmd": "xlayer", "op": "image", "id": id, "path": p.to_string_lossy().to_string()}));
        }
    })
    .detach();
}

/// Adds a layer, selects it and opens its Shape tab. Image layers ask for the picture right away.
fn add(kind: &str, cx: &mut App) {
    let before = core().xh.layers.len();
    backend::cmd(json!({"cmd": "xlayer", "op": "add", "kind": kind}));
    let top = { let c = core(); (c.xh.layers.len() > before).then(|| c.xh.layers.iter().map(|l| l.id).max()).flatten() };
    let s = sel(cx);
    s.menu = false;
    if let Some(id) = top {
        s.id = Some(id);
        s.tab = "shape".into();
        if kind == "image" { pick_image(id, cx); }
    }
    cx.refresh_windows();
}

/// Where a search hit lands: the tab, and the layer kind the control belongs to.
fn route(id: &str) -> Option<(&'static str, Option<Kind>)> {
    let tab = match ROWS.iter().find(|r| r.0 == id)?.2 {
        "Shape" => "shape",
        "Style" => "style",
        "Outline" => "outline",
        "Motion" => "motion",
        _ => return None,
    };
    let kind = match id {
        "x-arms" | "x-length" | "x-thickness" | "x-gap" | "x-rotation" => Some(Kind::Lines),
        "x-dotshape" | "x-dotsize" => Some(Kind::Dot),
        "x-radius" | "x-cthick" => Some(Kind::Circle),
        "x-image" | "x-scale" => Some(Kind::Image),
        _ => None,
    };
    Some((tab, kind))
}

fn hex(s: &str) -> Rgba {
    rgb(u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0))
}

fn err_line(s: &Value, cx: &App) -> Option<Div> {
    let e = s["xh"]["error"].as_str().filter(|e| !e.is_empty())?;
    let p = Palette::get(cx);
    Some(div().px(u(12.)).py(u(9.)).rounded(u(10.)).bg(alpha(p.bad, 0.12)).text_color(p.bad).text_size(u(12.5)).child(e.to_string()))
}

// ---------- small controls ----------

fn ibtn(id: String, ic: &str, tip: &str, danger: bool, on_click: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> Stateful<Div> {
    let p = Palette::get(cx);
    div()
        .id(ElementId::Name(format!("xi:{id}").into()))
        .flex_none()
        .size(u(26.))
        .rounded(u(8.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(p.dim)
        .cursor_pointer()
        .hover(move |s| s.bg(p.btn_hover).text_color(if danger { p.bad } else { p.text }))
        .on_click(move |_, w, cx| {
            cx.stop_propagation();
            on_click(w, cx);
        })
        .child(ico(ic, 15.))
        .tip(tip.to_string())
}

pub(super) fn ghost(id: &str, ic: &str, label: &str, tip: &str, on: bool, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, cx: &App) -> Stateful<Div> {
    let p = Palette::get(cx);
    div()
        .id(ElementId::Name(format!("xg:{id}").into()))
        .flex()
        .flex_none()
        .items_center()
        .gap(u(7.))
        .h(u(32.))
        .px(u(10.))
        .rounded(u(9.))
        .text_size(u(13.))
        .text_color(p.soft)
        .whitespace_nowrap()
        .when(on, |d| d.cursor_pointer().hover(move |s| s.bg(p.hover).text_color(p.text)).on_click(click))
        .when(!on, |d| d.opacity(0.4))
        .child(ico(ic, 16.))
        .child(label.to_string())
        .tip(tip.to_string())
}

fn row(id: &str, label: &str, sub: Option<&str>, dim: bool, last: bool, ctl: AnyElement, window: &mut Window, cx: &mut App) -> Div {
    kit::row(id.to_string(), label.to_string(), sub.map(|s| SharedString::from(s.to_string())), dim, last, window, cx).child(kit::ctl(dim).child(ctl))
}

struct Sl<'a> {
    id: &'static str,
    label: &'static str,
    sub: Option<&'static str>,
    key: &'static str,
    layer: u32,
    value: f64,
    reset: f64,
    opts: SliderOpts,
    dim: bool,
    last: bool,
    window: &'a mut Window,
}

fn slider(a: Sl, cx: &mut App) -> Div {
    let (lid, key, reset) = (a.layer, a.key, a.reset);
    let to: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, _| lset(lid, key, json!(reset)));
    kit::slider_row(a.id, a.label, a.sub.map(SharedString::from), a.value, a.opts, a.last, move |v, _, _| lset(lid, key, json!(v)), Some(to), a.window, cx)
        .when(a.dim, |d| d.opacity(0.45))
}

fn px_fmt(v: f64) -> String {
    format!("{v}px")
}

fn pct_fmt(v: f64) -> String {
    format!("{}%", (v * 100.0).round())
}

fn color_pick(id: &str, value: &str, on_change: impl Fn(String, &mut Window, &mut App) + 'static, window: &mut Window, cx: &mut App) -> AnyElement {
    let p = Palette::get(cx);
    let f = Rc::new(on_change);
    let ring = |c: Rgba, spread: f32| gpui::BoxShadow { color: c.into(), offset: gpui::point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: u(spread).to_pixels(window.rem_size()), inset: false };
    let swatches: Vec<_> = SWATCHES.iter().map(|&c| {
        let on = c.eq_ignore_ascii_case(value);
        let f = f.clone();
        div()
            .id(ElementId::Name(format!("{id}:{c}").into()))
            .size(u(24.))
            .rounded(u(8.))
            .bg(hex(c))
            .border_1()
            .border_color(gpui::rgba(0x00000077))
            .cursor_pointer()
            .when(on, |d| d.shadow(vec![ring(p.acc, 4.), ring(p.raise, 2.)]))
            .on_click(move |_, w, cx| f(c.to_string(), w, cx))
    }).collect();
    let picker = crate::ui::color::picker(format!("{id}:pick"), value, move |v, w, cx| f(v, w, cx), window, cx);
    div()
        .flex()
        .items_center()
        .gap(u(7.))
        .children(swatches)
        .child(div().ml(u(6.)).child(picker))
        .child(div().w(u(70.)).flex().justify_end().font_family("Cascadia Mono").text_size(u(12.)).text_color(p.dim).child(value.to_uppercase()))
        .into_any_element()
}

// ---------- the Designer tab ----------

pub struct Designer {
    rename: Entity<TextInput>,
    focus: FocusHandle,
    renaming: Option<(u32, bool)>,
    flash: Option<Instant>,
    msg: Say,
}

impl Says for Designer {
    fn say_mut(&mut self) -> &mut Say { &mut self.msg }
}

impl Designer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let rename = cx.new(|cx| TextInput::new(cx, "Layer name"));
        cx.subscribe_in(&rename, window, |this, _, e, window, cx| match e {
            InputEvent::Enter => { this.commit(cx); window.blur(cx); }
            InputEvent::Escape => { this.renaming = None; window.blur(cx); cx.notify(); }
            _ => {}
        })
        .detach();
        Designer { rename, focus: cx.focus_handle(), renaming: None, flash: None, msg: Say::default() }
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some((id, _)) = self.renaming.take() else { return };
        let name = self.rename.read(cx).text().trim().to_string();
        if !name.is_empty() { backend::cmd(json!({"cmd": "xlayer", "op": "rename", "id": id, "name": name})); }
        cx.notify();
    }

    fn general(&mut self, s: &Value, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = Palette::get(cx);
        let (on, smooth) = (s["xh"]["on"] == true, s["xh"]["smooth"] == true);
        let t1 = kit::toggle("x-on", on, false, |v, _, _| xset("on", json!(v)), window, cx);
        let t2 = kit::toggle("x-smooth", smooth, false, |v, _, _| xset("smooth", json!(v)), window, cx);
        let a = row("x-on", "Show crosshair", Some("Ctrl+Alt+C toggles it in game"), false, true, t1, window, cx).flex_1().min_w_0();
        let b = row("x-smooth", "Smooth edges", Some("Antialiased. Use even sizes for a perfectly centered crosshair"), false, true, t2, window, cx).flex_1().min_w_0().border_l_1().border_color(p.line);
        div().bg(p.panel).rounded(u(18.)).mb(u(12.)).p(u(8.)).child(kit::rows(cx).mx(u(0.)).mb(u(0.)).flex().child(a).child(b))
    }

    fn editor(&mut self, layers: &Layers, i: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = Palette::get(cx);
        let (l, has_image) = &layers[i];
        let lid = l.id;
        let image = l.kind == Kind::Image;
        let mut tab = cx.try_global::<Sel>().map(|s| s.tab.to_string()).unwrap_or_default();
        if !["shape", "style", "outline", "motion"].contains(&tab.as_str()) || (image && tab == "outline") { tab = "shape".into(); }

        if self.renaming.is_some_and(|r| r.0 != lid) { self.renaming = None; }
        if let Some((id, seen)) = self.renaming {
            let focused = self.rename.read(cx).is_focused(window);
            if focused && !seen { self.renaming = Some((id, true)); } else if !focused && seen { self.commit(cx); }
        }

        let name = if self.renaming.is_some() {
            kit::field(&self.rename, false, window, cx).h(u(30.)).flex_1().min_w_0().into_any_element()
        } else {
            let text = l.name.clone();
            div()
                .id("x-name")
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(u(8.))
                .cursor_pointer()
                .text_color(p.text)
                .hover(move |s| s.text_color(p.acc2))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.rename.update(cx, |i, cx| i.set_text(text.clone(), cx));
                    this.renaming = Some((lid, false));
                    TextInput::focus(&this.rename, window, cx);
                    this.rename.update(cx, |i, cx| i.select_everything(window, cx));
                    cx.notify();
                }))
                .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).truncate().child(l.name.clone()))
                .child(div().text_color(p.mute).child(kit::icon("pen", 13.)))
                .tip("Rename")
                .into_any_element()
        };
        let vis = kit::toggle(format!("xv:{lid}"), l.visible, false, move |v, _, _| lset(lid, "visible", json!(v)), window, cx);
        let head = div()
            .flex()
            .items_center()
            .gap(u(12.))
            .pt(u(12.))
            .pb(u(8.))
            .px(u(8.))
            .child(div().size(u(30.)).flex_none().rounded(u(10.)).bg(alpha(p.acc, 0.12)).text_color(p.acc2).flex().items_center().justify_center().child(ico(kind_icon(l.kind), 16.)))
            .child(name)
            .child(div().flex().items_center().gap(u(8.)).text_size(u(12.5)).text_color(p.dim).child("Visible").child(vis));

        let mut opts = vec![("shape", "Shape", None), ("style", "Style", None)];
        if !image { opts.push(("outline", "Outline", None)); }
        opts.push(("motion", "Motion", None));
        let tabs = kit::seg("xd-tabs", &tab, &opts, false, |v, _, cx| { sel(cx).tab = v.to_string().into(); cx.refresh_windows(); }, window, cx);

        let rows = match tab.as_str() {
            "style" => self.style(l, window, cx),
            "outline" => self.outline(l, window, cx),
            "motion" => self.motion(l, window, cx),
            _ => self.shape(l, *has_image, window, cx),
        };
        let hint = (tab == "motion").then(|| div().px(u(16.)).pb(u(10.)).text_size(u(12.5)).text_color(p.mute).child("Animated layers use a little more CPU while the crosshair is on"));
        div()
            .bg(p.panel)
            .rounded(u(18.))
            .mb(u(12.))
            .overflow_hidden()
            .child(head)
            .child(div().px(u(8.)).pb(u(8.)).child(tabs))
            .child(kit::rows(cx).mb(u(if hint.is_some() { 0. } else { 8. })).children(rows))
            .children(hint.map(|h| h.pt(u(8.))))
    }

    fn shape(&mut self, l: &Layer, has_image: bool, window: &mut Window, cx: &mut App) -> Vec<Div> {
        let p = Palette::get(cx);
        let lid = l.id;
        let o = |min, max, step, format: fn(f64) -> String| SliderOpts { format, ..SliderOpts::new(min, max, step) };
        match l.kind {
            Kind::Lines => {
                let arms = div().flex().gap(u(6.)).children([("top", "Top", l.top), ("bottom", "Bottom", l.bottom), ("left", "Left", l.left), ("right", "Right", l.right)].map(|(k, label, on)| {
                    div()
                        .id(ElementId::Name(format!("arm:{k}").into()))
                        .px(u(13.))
                        .py(u(7.))
                        .rounded(u(10.))
                        .text_size(u(13.))
                        .cursor_pointer()
                        .when(on, |d| d.bg(alpha(p.acc, 0.15)).text_color(p.acc2))
                        .when(!on, |d| d.bg(p.bg).border_1().border_color(p.line).text_color(p.dim))
                        .on_click(move |_, _, _| lset(lid, k, json!(!on)))
                        .child(label)
                }));
                vec![
                    row("x-arms", "Arms", None, false, false, arms.into_any_element(), window, cx),
                    slider(Sl { id: "x-length", label: "Length", sub: None, key: "length", layer: lid, value: l.length, reset: 7., opts: o(0., 120., 1., px_fmt), dim: false, last: false, window }, cx),
                    slider(Sl { id: "x-thickness", label: "Thickness", sub: None, key: "thickness", layer: lid, value: l.thickness, reset: 2., opts: o(0.5, 24., 0.5, px_fmt), dim: false, last: false, window }, cx),
                    slider(Sl { id: "x-gap", label: "Gap", sub: None, key: "gap", layer: lid, value: l.gap, reset: 4., opts: o(0., 120., 1., px_fmt), dim: false, last: false, window }, cx),
                    slider(Sl { id: "x-rotation", label: "Rotation", sub: None, key: "rotation", layer: lid, value: l.rotation, reset: 0., opts: o(0., 360., 1., |v| format!("{v}°")), dim: false, last: true, window }, cx),
                ]
            }
            Kind::Dot => {
                let shape = kit::seg("x-dotshape", if l.square { "true" } else { "false" }, &[("true", "Square", None), ("false", "Round", None)], false, move |v, _, _| lset(lid, "square", json!(v == "true")), window, cx);
                vec![
                    row("x-dotshape", "Shape", Some("Round dots need 4px or more"), false, false, shape, window, cx),
                    slider(Sl { id: "x-dotsize", label: "Size", sub: None, key: "size", layer: lid, value: l.size, reset: 2., opts: o(1., 64., 1., px_fmt), dim: false, last: true, window }, cx),
                ]
            }
            Kind::Circle => vec![
                slider(Sl { id: "x-radius", label: "Radius", sub: None, key: "radius", layer: lid, value: l.radius, reset: 12., opts: o(1., 200., 1., px_fmt), dim: false, last: false, window }, cx),
                slider(Sl { id: "x-cthick", label: "Thickness", sub: None, key: "thickness", layer: lid, value: l.thickness, reset: 1.5, opts: o(0.5, 24., 0.5, px_fmt), dim: false, last: true, window }, cx),
            ],
            Kind::Image => {
                let pic = core().xh.layer(lid).and_then(|c| c.img.as_ref().map(|i| (i.w, i.h)));
                let choose = kit::button(format!("xd-pick:{lid}"), if has_image { "Replace image" } else { "Choose image" }, Btn::Plain, Some("image"), move |_, _, cx| pick_image(lid, cx), cx).into_any_element();
                let sub = if has_image { "PNG, kept at up to 128 px" } else { "No image yet. Pick a PNG" };
                let mut v = vec![
                    row("x-image", "Image", Some(sub), false, false, choose, window, cx),
                    slider(Sl { id: "x-scale", label: "Scale", sub: None, key: "scale", layer: lid, value: l.scale, reset: 1., opts: o(0.25, 4., 0.05, |v| format!("{v}x")), dim: !has_image, last: !has_image, window }, cx),
                ];
                if let Some((w, h)) = pic {
                    let size = div().text_color(p.dim).text_size(u(13.)).child(format!("{} × {} px", (w as f64 * l.scale).round(), (h as f64 * l.scale).round())).into_any_element();
                    v.push(row("x-size", "Size", None, false, true, size, window, cx));
                }
                v
            }
        }
    }

    fn style(&mut self, l: &Layer, window: &mut Window, cx: &mut App) -> Vec<Div> {
        let lid = l.id;
        let off: fn(f64) -> String = |v| format!("{}{v}px", if v > 0.0 { "+" } else { "" });
        let o = SliderOpts { zero: 0., format: off, ..SliderOpts::new(-100., 100., 1.) };
        let mut v = vec![];
        if l.kind != Kind::Image {
            v.push(row("x-color", "Color", None, false, false, color_pick("x-color", &l.color, move |c, _, _| lset(lid, "color", json!(c)), window, cx), window, cx).flex_wrap());
        }
        v.push(slider(Sl { id: "x-opacity", label: "Opacity", sub: None, key: "opacity", layer: lid, value: l.opacity, reset: 1., opts: SliderOpts { format: pct_fmt, ..SliderOpts::new(0., 1., 0.05) }, dim: false, last: false, window }, cx));
        v.push(slider(Sl { id: "x-offx", label: "Offset X", sub: Some("Moves this layer only"), key: "offsetX", layer: lid, value: l.offset_x, reset: 0., opts: SliderOpts { zero: 0., format: off, ..SliderOpts::new(-100., 100., 1.) }, dim: false, last: false, window }, cx));
        v.push(slider(Sl { id: "x-offy", label: "Offset Y", sub: None, key: "offsetY", layer: lid, value: l.offset_y, reset: 0., opts: o, dim: false, last: true, window }, cx));
        v
    }

    fn outline(&mut self, l: &Layer, window: &mut Window, cx: &mut App) -> Vec<Div> {
        let lid = l.id;
        let on = l.outline.on;
        let toggle = kit::toggle(format!("xo:{lid}"), on, false, move |v, _, _| lset(lid, "outline.on", json!(v)), window, cx);
        vec![
            row("x-outline", "Show outline", None, false, false, toggle, window, cx),
            slider(Sl { id: "x-owidth", label: "Width", sub: None, key: "outline.width", layer: lid, value: l.outline.width, reset: 1., opts: SliderOpts { format: px_fmt, ..SliderOpts::new(0., 16., 0.5) }, dim: !on, last: false, window }, cx),
            row("x-ocolor", "Color", None, !on, false, color_pick("x-ocolor", &l.outline.color, move |c, _, _| lset(lid, "outline.color", json!(c)), window, cx), window, cx).flex_wrap(),
            slider(Sl { id: "x-oopacity", label: "Opacity", sub: None, key: "outline.opacity", layer: lid, value: l.outline.opacity, reset: 0.85, opts: SliderOpts { format: pct_fmt, ..SliderOpts::new(0., 1., 0.05) }, dim: !on, last: true, window }, cx),
        ]
    }

    fn motion(&mut self, l: &Layer, window: &mut Window, cx: &mut App) -> Vec<Div> {
        use crate::crosshair::AnimKind;
        let lid = l.id;
        let k = match l.anim.kind { AnimKind::None => "none", AnimKind::Pulse => "pulse", AnimKind::Spin => "spin", AnimKind::Breathe => "breathe" };
        let kinds = kit::seg("x-anim", k, &[("none", "None", None), ("pulse", "Pulse", None), ("spin", "Spin", None), ("breathe", "Breathe", None)], false, move |v, _, _| lset(lid, "anim.kind", json!(v)), window, cx);
        let still = l.anim.kind == AnimKind::None;
        let spin = l.anim.kind == AnimKind::Spin;
        let mut v = vec![
            row("x-anim", "Animation", None, false, false, kinds, window, cx),
            slider(Sl { id: "x-speed", label: "Speed", sub: Some("Cycles per second"), key: "anim.speed", layer: lid, value: l.anim.speed, reset: 1., opts: SliderOpts { format: |v| format!("{v}/s"), ..SliderOpts::new(0.1, 4., 0.1) }, dim: still, last: spin, window }, cx),
        ];
        if !spin {
            v.push(slider(Sl { id: "x-amount", label: "Amount", sub: None, key: "anim.amount", layer: lid, value: l.anim.amount, reset: 0.5, opts: SliderOpts { format: pct_fmt, ..SliderOpts::new(0., 1., 0.05) }, dim: still, last: true, window }, cx));
        }
        v
    }
}

impl Render for Designer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = Store::get(cx).clone();
        let layers = layers_of(&s);
        if window.focused(cx).is_none() { window.focus(&self.focus, cx); }

        let flash = cx.global::<kit::Flash>().0.clone();
        if let Some((id, at)) = flash && self.flash != Some(at) {
            self.flash = Some(at);
            if let Some((tab, kind)) = route(&id) {
                let want = kind.and_then(|k| layers.iter().rev().find(|l| l.0.kind == k).map(|l| l.0.id));
                let keep = current(&layers, cx).is_some_and(|i| kind.is_none_or(|k| layers[i].0.kind == k));
                let g = sel(cx);
                g.tab = tab.into();
                if !keep && let Some(w) = want { g.id = Some(w); }
            }
        }

        let general = self.general(&s, window, cx);
        let editor = current(&layers, cx).map(|i| self.editor(&layers, i, window, cx));
        div()
            .id("designer")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let m = e.keystroke.modifiers;
                if !m.control || window.focused(cx).as_ref() != Some(&this.focus) { return; }
                match (e.keystroke.key.as_str(), m.shift) {
                    ("z", false) => backend::cmd(json!({"cmd": "xundo"})),
                    ("z", true) | ("y", false) => backend::cmd(json!({"cmd": "xredo"})),
                    _ => {}
                }
            }))
            .children(err_line(&s, cx).map(|e| e.mb(u(12.))))
            .child(general)
            .children(editor)
    }
}

// ---------- the toolbar on every Crosshair tab ----------

#[derive(PartialEq, Clone, Copy)]
enum Form {
    None,
    Save,
    Import,
}

pub struct Bar {
    name: Entity<TextInput>,
    code: Entity<TextInput>,
    form: Form,
    saved: bool,
    msg: Say,
}

impl Says for Bar {
    fn say_mut(&mut self) -> &mut Say { &mut self.msg }
}

impl Bar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| TextInput::new(cx, "Name, e.g. ARMO Night"));
        let code = cx.new(|cx| TextInput::new(cx, "Paste a crosshair code, e.g. abbf-0252-gwq4-…"));
        cx.subscribe(&name, |this, _, e, cx| match e {
            InputEvent::Enter => this.save(cx),
            InputEvent::Escape => { this.form = Form::None; cx.notify(); }
            _ => {}
        })
        .detach();
        cx.subscribe(&code, |this, _, e, cx| match e {
            InputEvent::Enter => this.import(cx),
            InputEvent::Escape => { this.form = Form::None; cx.notify(); }
            _ => {}
        })
        .detach();
        Bar { name, code, form: Form::None, saved: false, msg: Say::default() }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let name: String = self.name.read(cx).text().trim().chars().take(40).collect();
        if name.is_empty() { return; }
        backend::cmd(json!({"cmd": "xhsave", "name": name}));
        self.name.update(cx, |i, cx| i.set_text("", cx));
        self.form = Form::None;
        self.saved = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1200)).await;
            let _ = this.update(cx, |t, cx| { t.saved = false; cx.notify(); });
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let code = self.code.read(cx).text().trim().to_string();
        if code.is_empty() { return; }
        let r = core().import_xh_ex(&code);
        match r {
            Ok((name, dropped)) => {
                self.say(format!("Added \"{name}\" to My crosshairs{}", if dropped > 0 { NO_SHARE } else { "" }), cx);
                self.code.update(cx, |i, cx| i.set_text("", cx));
                self.form = Form::None;
                Store::refresh(cx);
            }
            Err(e) => self.say(e, cx),
        }
    }

    fn export_image(&mut self, cx: &mut Context<Self>) {
        let (png, name) = {
            let c = core();
            let name = c.saved.iter().find(|s| s.cfg.design_eq(&c.xh)).map(|s| s.name.clone()).unwrap_or_default();
            (crate::crosshair::png_scaled(&c.xh), name)
        };
        if png.is_empty() { return self.say("Nothing to save, all layers are hidden".into(), cx); }
        let name: String = name.chars().filter(|ch| !r#"\/:*?"<>|"#.contains(*ch)).collect();
        let name = if name.trim().is_empty() { "crosshair".to_string() } else { name.trim().to_string() };
        let path = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads").join(format!("Raven crosshair {name} {}.png", super::settings::local_stamp()));
        match std::fs::write(&path, png) {
            Ok(()) => {
                let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
                self.say("Saved the picture to Downloads".into(), cx);
            }
            Err(e) => self.say(format!("Couldn't save the picture: {e}"), cx),
        }
    }

    fn share(&mut self, images: bool, cx: &mut Context<Self>) {
        let code = {
            let c = core();
            let name = c.saved.iter().find(|s| s.cfg.design_eq(&c.xh)).map(|s| s.name.clone()).unwrap_or_default();
            c.export_xh(None, &name)
        };
        cx.write_to_clipboard(ClipboardItem::new_string(code));
        self.say(format!("Copied the code for this crosshair. Send it to a friend{}", if images { NO_SHARE } else { "" }), cx);
    }
}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = Store::get(cx).clone();
        let images = layers_of(&s).iter().any(|l| l.1);
        let designer = super::item(cx) == "designer";
        let (undo, redo) = (s["xh"]["canUndo"] == true, s["xh"]["canRedo"] == true);
        let toggle = |f: Form| cx.listener(move |this: &mut Bar, _: &ClickEvent, window, cx| {
            this.form = if this.form == f { Form::None } else { f };
            if this.form != Form::None { TextInput::focus(if f == Form::Save { &this.name } else { &this.code }, window, cx); }
            cx.notify();
        });
        let bar = div()
            .flex()
            .items_center()
            .gap(u(2.))
            .mb(u(8.))
            .when(designer, |d| d
                .child(ghost("undo", "undo", "Undo", "Ctrl+Z", undo, |_, _, _| backend::cmd(json!({"cmd": "xundo"})), cx))
                .child(ghost("redo", "redo", "Redo", "Ctrl+Shift+Z", redo, |_, _, _| backend::cmd(json!({"cmd": "xredo"})), cx)))
            .child(div().flex_1())
            .child(ghost("save", if self.saved { "check" } else { "bookmark" }, "Save", "Save to My crosshairs", true, toggle(Form::Save), cx))
            .child(ghost("share", "share", "Share", "Copy a share code", true, cx.listener(move |this, _, _, cx| this.share(images, cx)), cx))
            .child(ghost("image", "image", "Image", "Save the crosshair as a PNG picture", true, cx.listener(|this, _, _, cx| this.export_image(cx)), cx))
            .child(ghost("import", "download", "Import", "Add a crosshair from a code", true, toggle(Form::Import), cx));
        let (input, label, click): (Entity<TextInput>, &str, Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>) = if self.form == Form::Save {
            (self.name.clone(), "Save", Box::new(cx.listener(|this, _, _, cx| this.save(cx))))
        } else {
            (self.code.clone(), "Import", Box::new(cx.listener(|this, _, _, cx| this.import(cx))))
        };
        let form = (self.form != Form::None).then(|| {
            div().flex().gap(u(8.)).mb(u(8.))
                .child(kit::field(&input, self.form == Form::Import, window, cx).flex_1().min_w_0())
                .child(kit::button(format!("xb-{label}"), label, Btn::Solid, None, click, cx))
        });
        let msg = self.msg.0.clone().map(|m| kit::msg("xh-bar", m, window, cx).mb(u(8.)));
        div().child(bar).children(form).children(msg)
    }
}

// ---------- the layer list (aside) ----------

fn thumb(l: &Layer, has_image: bool, smooth: bool, window: &Window, cx: &App) -> AnyElement {
    let p = Palette::get(cx);
    let frame = div().size(u(30.)).flex_none().rounded(u(8.)).bg(rgb(0x16161c)).flex().items_center().justify_center().overflow_hidden().text_color(p.mute);
    if l.kind == Kind::Image && !has_image { return frame.child(ico("image", 15.)).into_any_element(); }
    let mut one = Xh { on: true, smooth, layers: vec![Layer { visible: true, ..l.clone() }], ..Xh::default() };
    let mut key = format!("t:{}", serde_json::to_string(&one).unwrap_or_default());
    if has_image && let Some(pic) = core().xh.layer(l.id).and_then(|c| c.img.clone()) {
        key.push_str(&format!(":{:p}", Arc::as_ptr(&pic)));
        one.layers[0].img = Some(pic);
    }
    let (image, side) = shot(&one, key, 1, None);
    if side == 0 { return frame.into_any_element(); }
    let size = px(side as f32 / window.scale_factor());
    frame.child(img(image).w(size).h(size).max_w_full().max_h_full().flex_none()).into_any_element()
}

pub fn list(s: &Value, window: &mut Window, cx: &mut App) -> Div {
    let p = Palette::get(cx);
    let layers = layers_of(s);
    let smooth = s["xh"]["smooth"] == true;
    let cur = current(&layers, cx);
    let n = layers.len();
    let menu = cx.try_global::<Sel>().is_some_and(|s| s.menu);

    let rows: Vec<_> = layers.iter().enumerate().rev().map(|(i, (l, has_image))| {
        let id = l.id;
        let on = cur == Some(i);
        let tag = |k: &str| format!("{k}{id}");
        let acts = div()
            .absolute()
            .right(u(40.))
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .px(u(2.))
            .rounded(u(8.))
            .bg(if on { mix(p.panel, p.acc, 0.14) } else { p.hover })
            .opacity(0.)
            .group_hover("ly", |s| s.opacity(1.))
            .when(i + 1 < n, |d| d.child(ibtn(tag("up"), "up", "Move up", false, move |_, _| backend::cmd(json!({"cmd": "xlayer", "op": "move", "id": id, "to": i + 1})), cx)))
            .when(i > 0, |d| d.child(ibtn(tag("dn"), "down", "Move down", false, move |_, _| backend::cmd(json!({"cmd": "xlayer", "op": "move", "id": id, "to": i - 1})), cx)))
            .child(ibtn(tag("dup"), "copy", "Duplicate", false, move |_, _| lop("duplicate", id), cx))
            .child(ibtn(tag("del"), "trash", "Delete", true, move |_, _| lop("remove", id), cx));
        let vis = l.visible;
        div()
            .id(ElementId::Name(format!("ly:{id}").into()))
            .group("ly")
            .relative()
            .flex()
            .items_center()
            .gap(u(10.))
            .h(u(44.))
            .pl(u(6.))
            .pr(u(8.))
            .rounded(u(10.))
            .cursor_pointer()
            .bg(if on { alpha(p.acc, 0.14) } else { alpha(p.hover, 0.) })
            .when(!on, |d| d.hover(move |s| s.bg(p.hover)))
            .on_click(move |_, _, cx| select(id, cx))
            .child(thumb(l, *has_image, smooth, window, cx))
            .child(div().flex_1().min_w_0().truncate().text_size(u(13.5)).text_color(if vis { p.text } else { p.mute }).child(l.name.clone()))
            .child(ibtn(tag("eye"), if vis { "eye" } else { "eye-off" }, if vis { "Hide" } else { "Show" }, false, move |_, _| lset(id, "visible", json!(!vis)), cx).text_color(if vis { p.dim } else { p.mute }))
            .child(acts)
    }).collect();

    let kinds = menu.then(|| {
        let a = kit::appear("view:xl-menu", 200., window, cx);
        div().flex().flex_col().p(u(4.)).rounded(u(12.)).bg(p.raise).opacity(a).children(KINDS.iter().map(|&(k, label, ic)| {
            div()
                .id(ElementId::Name(format!("xl-k:{k}").into()))
                .flex()
                .items_center()
                .gap(u(10.))
                .h(u(34.))
                .px(u(10.))
                .rounded(u(8.))
                .text_size(u(13.5))
                .text_color(p.soft)
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover).text_color(p.text))
                .on_click(move |_, _, cx| add(k, cx))
                .child(ico(ic, 16.))
                .child(label)
        }))
    });
    if !menu { kit::reset_appear("view:xl-menu", cx); }

    let add_btn = kit::button("xl-add", if menu { "Cancel" } else { "Add layer" }, Btn::Plain, Some(if menu { "x" } else { "plus" }), |_, _, cx| { let s = sel(cx); s.menu = !s.menu; cx.refresh_windows(); }, cx).w_full();
    div()
        .flex()
        .flex_col()
        .gap(u(8.))
        .child(div().flex().items_center().justify_between().mt(u(6.)).child(kit::label("Layers", cx)).child(div().text_size(u(11.)).text_color(p.mute).child(format!("{n} of 32"))))
        .child(div().flex().flex_col().gap(u(2.)).children(rows))
        .children(kinds)
        .child(add_btn)
        .children(err_line(s, cx))
}
