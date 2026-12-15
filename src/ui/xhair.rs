//! Crosshair section: Library, My crosshairs, Designer, Position, and the live preview aside.

use super::input::{InputEvent, TextInput};
use super::kit::{self, icon, Btn, SliderOpts, Tooltipped};
use super::layers::{self, Bar, Designer};
use super::theme::{alpha, mix, rgb, u, Palette, Prefs};
use super::{Hit, Section, Store};
use crate::backend::{self, core};
use crate::crosshair::{self, Xh};
use gpui::{
    canvas, div, fill, img, linear_color_stop, linear_gradient, prelude::*, px, relative, AnyElement, App, Bounds,
    ClipboardItem, Context, CursorStyle, Div, ElementId, Entity, FontWeight, Image, ImageFormat, MouseButton,
    ObjectFit, Pixels, PromptLevel, Rgba, SharedString, Window,
};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

// ---------- data ----------

const SHAPE: &str = r##"{"lines":true,"length":6,"thickness":2,"gap":3,"rotation":0,"top":true,"bottom":true,"left":true,"right":true,"dot":false,"dotSize":2,"dotSquare":true,"circle":false,"radius":12,"circleThickness":1.5,"smooth":false,"opacity":1,"color":"#39ff88","outline":true,"outlineWidth":1,"outlineColor":"#000000","outlineOpacity":0.85}"##;

const LIB: &[(&str, &str, &str)] = &[
    ("Classic", "Field Green", "{}"),
    ("Classic", "Red Thin", r##"{"color":"#ff3b3b","thickness":2,"length":7,"gap":4}"##),
    ("Classic", "Cyan Box", r##"{"color":"#2fe6e6","length":5,"dot":true}"##),
    ("Classic", "White Bold", r##"{"color":"#ffffff","thickness":4,"length":8,"gap":4}"##),
    ("Classic", "Violet Plus", r##"{"color":"#b04cff","thickness":4,"length":6,"gap":0,"outline":false}"##),
    ("Classic", "Amber", r##"{"color":"#ffb020","thickness":2,"length":5,"gap":2}"##),
    ("Dot", "Pin Dot", r##"{"lines":false,"dot":true,"dotSize":4}"##),
    ("Dot", "Red Dot", r##"{"lines":false,"dot":true,"dotSize":6,"dotSquare":false,"color":"#ff3b3b","smooth":true}"##),
    ("Dot", "Micro", r##"{"lines":false,"dot":true,"dotSize":2,"color":"#ffffff"}"##),
    ("Dot", "Magenta Dot", r##"{"lines":false,"dot":true,"dotSize":4,"dotSquare":false,"color":"#ff3bd2","smooth":true}"##),
    ("Tactical", "T-Shape", r##"{"top":false,"length":7}"##),
    ("Tactical", "X-Ray", r##"{"rotation":45,"color":"#ffffff","length":6,"gap":4,"smooth":true}"##),
    ("Tactical", "Wide Gap", r##"{"color":"#ffd23f","length":9,"gap":9,"dot":true}"##),
    ("Tactical", "Longshot", r##"{"color":"#ffffff","thickness":2,"length":28,"gap":6,"dot":true,"dotSize":2}"##),
    ("Tactical", "Brackets", r##"{"color":"#2fe6e6","thickness":2,"length":4,"gap":8,"rotation":45,"smooth":true,"dot":true,"dotSize":2}"##),
    ("Circle", "Ring Dot", r##"{"lines":false,"circle":true,"radius":10,"dot":true,"dotSquare":false,"dotSize":4,"smooth":true}"##),
    ("Circle", "Ring Cross", r##"{"circle":true,"radius":12,"thickness":2,"length":5,"gap":7,"color":"#ffffff","smooth":true}"##),
    ("Circle", "Halo", r##"{"lines":false,"circle":true,"radius":6,"circleThickness":2,"color":"#2fe6e6","smooth":true}"##),
    ("Circle", "Scope", r##"{"circle":true,"radius":22,"circleThickness":1,"thickness":2,"length":16,"gap":4,"color":"#ff3b3b","smooth":true,"dot":true,"dotSize":2}"##),
    ("Minimal", "Tiny Plus", r##"{"color":"#ffffff","thickness":2,"length":3,"gap":1}"##),
    ("Minimal", "Gap Dot", r##"{"thickness":2,"length":4,"gap":5,"dot":true,"dotSize":2}"##),
    ("Minimal", "Ghost", r##"{"color":"#ffffff","opacity":0.55,"outline":false}"##),
    ("Minimal", "No Outline", r##"{"outline":false,"color":"#39ff88","thickness":2,"length":5,"gap":2}"##),
];

const CATS: &[&str] = &["All", "Classic", "Dot", "Tactical", "Circle", "Minimal"];

const POSITION_ROWS: &[(&str, &str)] = &[("p-mode", "Position mode"), ("p-offx", "Offset X"), ("p-offy", "Offset Y"), ("p-xy", "Exact pixel X / Y")];

const BGS: &[(&str, &str, Option<&str>)] = &[("grid", "Grid", None), ("dark", "Dark", None), ("night", "Night", None), ("sky", "Day", None)];

/// Library entries as the shape-only payload sent with `xhset`, plus the full config for thumbnails.
static LIB_CFG: LazyLock<Vec<(Value, Xh)>> = LazyLock::new(|| {
    LIB.iter()
        .map(|l| {
            let mut v: Value = serde_json::from_str(SHAPE).unwrap_or_default();
            if let (Some(o), Ok(Value::Object(add))) = (v.as_object_mut(), serde_json::from_str::<Value>(l.2)) { o.extend(add); }
            let x = Xh::from_flat(&v);
            (v, x)
        })
        .collect()
});

pub fn hits(s: &Value, out: &mut Vec<Hit>) {
    let hit = |label: &str, path: String, item: &'static str, target: Option<&str>| Hit { label: label.into(), path, item, target: target.map(String::from), run: None };
    for (id, label, g) in layers::ROWS { out.push(hit(label, format!("Designer › {g}"), "designer", Some(id))); }
    for l in LIB { out.push(hit(l.1, format!("Library › {}", l.0), "library", None)); }
    for x in s["xhSaved"].as_array().into_iter().flatten() { out.push(hit(x["name"].as_str().unwrap_or(""), "My crosshairs".into(), "saved", None)); }
    for (id, label) in POSITION_ROWS { out.push(hit(label, "Crosshair › Position".into(), "position", Some(id))); }
}

pub fn init(window: &mut Window, cx: &mut App) -> Section {
    let page = cx.new(|cx| Page::new(window, cx));
    let aside = cx.new(|_| Aside { ticking: false });
    Section { page: page.into(), aside: Some(aside.into()), list: None }
}

fn set(k: &str, v: Value) {
    backend::cmd(json!({"cmd": "xh", "k": k, "v": v}));
}

fn xh_of(v: &Value) -> Xh {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

// ---------- images ----------

thread_local! {
    static IMGS: RefCell<HashMap<String, (Arc<Image>, u32)>> = RefCell::default();
}

fn cached(key: String, make: impl FnOnce() -> (Vec<u8>, u32)) -> (Arc<Image>, u32) {
    IMGS.with(|m| {
        let mut m = m.borrow_mut();
        // ponytail: drop everything past 600 entries (slider drags make one per value), an LRU if it ever matters.
        if m.len() > 600 { m.clear(); }
        m.entry(key).or_insert_with(|| { let (b, s) = make(); (Arc::new(Image::from_bytes(ImageFormat::Png, b)), s) }).clone()
    })
}

fn encode(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut wr) = enc.write_header() { let _ = wr.write_image_data(rgba); }
    }
    out
}

/// The crosshair at exact device pixels times `zoom`, `t` seconds into its animations (none: at rest). Upscaled
/// here with nearest neighbour because GPUI samples images smoothly, which would blur the pixels.
pub(super) fn shot(x: &Xh, key: String, zoom: u32, t: Option<f64>) -> (Arc<Image>, u32) {
    cached(format!("{zoom}:{key}"), || {
        let im = match t { Some(t) => crosshair::render_at(x, t), None => crosshair::render(x) };
        let (s, z) = (im.side(), zoom.max(1) as usize);
        let n = s * z;
        let mut px = vec![0u8; n * n * 4];
        for y in 0..n {
            for c in 0..n {
                let (src, dst) = (((y / z) * s + c / z) * 4, (y * n + c) * 4);
                px[dst..dst + 4].copy_from_slice(&im.px[src..src + 4]);
            }
        }
        (encode(n as u32, n as u32, &px), n as u32)
    })
}

fn pix(x: &Xh, zoom: u32, window: &Window) -> AnyElement {
    let (image, side) = shot(x, serde_json::to_string(x).unwrap_or_default(), zoom, None);
    let size = px(side as f32 / window.scale_factor());
    img(image).w(size).h(size).flex_none().into_any_element()
}

/// `radial-gradient(circle at cx cy, inner, outer)` as a small image, stretched to fill its box.
fn radial(w: u32, h: u32, cx: f32, cy: f32, inner: Rgba, outer: Rgba, round: f32) -> AnyElement {
    let key = format!("r{w}x{h}:{cx}:{cy}:{inner:?}:{outer:?}");
    let (image, _) = cached(key, || {
        let (ox, oy) = (cx * w as f32, cy * h as f32);
        let r = [(0., 0.), (w as f32, 0.), (0., h as f32), (w as f32, h as f32)].iter().map(|(x, y)| ((x - ox).powi(2) + (y - oy).powi(2)).sqrt()).fold(1f32, f32::max);
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let t = (((x as f32 + 0.5 - ox).powi(2) + (y as f32 + 0.5 - oy).powi(2)).sqrt() / r).min(1.0);
                let c = mix(inner, outer, t);
                px.extend([c.r, c.g, c.b, c.a].map(|v| (v * 255.0).round() as u8));
            }
        }
        (encode(w, h, &px), w)
    });
    img(image).absolute().inset_0().size_full().rounded(u(round)).object_fit(ObjectFit::Fill).into_any_element()
}

/// Preview backgrounds: `.bg-grid`, `.bg-dark`, `.bg-night`, `.bg-sky`. Painted as quads so the corners follow the frame.
fn backdrop(k: &str) -> AnyElement {
    const R: f32 = 16.0;
    let k = k.to_string();
    canvas(|_, _, _| {}, move |b: Bounds<Pixels>, _, window, _| {
        let sc = window.rem_size() / 16.0;
        let r = sc * R;
        let corners = |top: bool, bottom: bool| gpui::Corners {
            top_left: if top { r } else { px(0.) },
            top_right: if top { r } else { px(0.) },
            bottom_left: if bottom { r } else { px(0.) },
            bottom_right: if bottom { r } else { px(0.) },
        };
        let bands = |window: &mut Window, stops: &[(f32, u32)]| {
            let n = stops.len() - 1;
            for (i, w) in stops.windows(2).enumerate() {
                let ((a, ca), (z, cz)) = (w[0], w[1]);
                let band = Bounds::new(gpui::point(b.left(), b.top() + b.size.height * a), gpui::size(b.size.width, b.size.height * (z - a)));
                window.paint_quad(fill(band, linear_gradient(180., linear_color_stop(rgb(ca), 0.), linear_color_stop(rgb(cz), 1.))).corner_radii(corners(i == 0, i == n - 1)));
            }
        };
        match k.as_str() {
            "dark" => window.paint_quad(fill(b, rgb(0x08080b)).corner_radii(corners(true, true))),
            "night" => bands(window, &[(0., 0x0c1020), (0.58, 0x18203a), (0.66, 0x232c48), (0.69, 0x0d1016), (1., 0x07080b)]),
            "sky" => bands(window, &[(0., 0x6f9fd0), (0.58, 0xa9cbe8), (0.66, 0xd4e6f3), (0.69, 0x6d7a4c), (1., 0x48532f)]),
            _ => {
                window.paint_quad(fill(b, rgb(0x16161c)).corner_radii(corners(true, true)));
                let (step, line, c) = (sc * 20.0, sc * 1.0, b.center());
                let mut x = c.x - step / 2.0;
                while x > b.left() { x -= step; }
                while x < b.right() {
                    let edge = x < b.left() + r || x > b.right() - r;
                    let (t, h) = if edge { (b.top() + r, b.size.height - r * 2.0) } else { (b.top(), b.size.height) };
                    window.paint_quad(fill(Bounds::new(gpui::point(x, t), gpui::size(line, h)), rgb(0x26262f)));
                    x += step;
                }
                let mut y = c.y - step / 2.0;
                while y > b.top() { y -= step; }
                while y < b.bottom() {
                    let edge = y < b.top() + r || y > b.bottom() - r;
                    let (l, w) = if edge { (b.left() + r, b.size.width - r * 2.0) } else { (b.left(), b.size.width) };
                    window.paint_quad(fill(Bounds::new(gpui::point(l, y), gpui::size(w, line)), rgb(0x26262f)));
                    y += step;
                }
            }
        }
    })
    .size_full()
    .into_any_element()
}
// ---------- shared bits ----------

/// Short-lived status line under a form (1.x `useMsg`): clears itself after 4 s.
#[derive(Default)]
pub(super) struct Say(pub(super) Option<SharedString>, pub(super) usize);

pub(super) trait Says: 'static + Sized {
    fn say_mut(&mut self) -> &mut Say;

    fn say(&mut self, text: String, cx: &mut Context<Self>) {
        let s = self.say_mut();
        s.1 += 1;
        s.0 = Some(text.into());
        let seq = s.1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |t, cx| {
                let s = t.say_mut();
                if s.1 == seq { s.0 = None; cx.notify(); }
            });
        })
        .detach();
    }
}

/// Copies a share code and says so.
fn share<T: Says>(this: &mut T, index: Option<usize>, name: &str, label: &str, cx: &mut Context<T>) {
    let code = core().export_xh(index, name);
    cx.write_to_clipboard(ClipboardItem::new_string(code));
    this.say(format!("Copied the code for {label}. Send it to a friend"), cx);
}

/// Crosshair entrance with a per-tile delay, like 1.x `tile-in` (delay = min(i, 14) × 24 ms).
/// Keys start with "view:" so they replay whenever the page is opened again.
fn stagger(key: String, i: usize, window: &mut Window, cx: &mut App) -> f32 {
    let (delay, ms) = (i.min(14) as f32 * 24.0, 420.0);
    let a = kit::appear(key, delay + ms, window, cx);
    let t = 1.0 - (1.0 - a).cbrt();
    kit::ease(((t * (delay + ms) - delay) / ms).clamp(0.0, 1.0))
}

fn tile(id: SharedString, image: AnyElement, name: String, on: bool, a: f32, action: AnyElement, always: bool, on_pick: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> AnyElement {
    let p = Palette::get(cx);
    div()
        .id(ElementId::Name(id))
        .group("tile")
        .relative()
        .top(u(10.0 * (1.0 - a)))
        .opacity(a)
        .aspect_ratio(1.2)
        .flex()
        .items_center()
        .justify_center()
        .bg(if on { mix(p.panel, p.acc, 0.1) } else { p.panel })
        .rounded(u(16.))
        .border_1()
        .border_color(if on { p.acc } else { alpha(p.line, 0.6) })
        .when(on, |d| d.shadow(vec![kit::glow(alpha(p.acc, 0.22), 18.)]))
        .when(!on, |d| d.hover(|s| s.bg(p.raise).border_color(p.line)))
        .cursor_pointer()
        .overflow_hidden()
        .on_click(move |_, w, cx| on_pick(w, cx))
        .child(image)
        .child(div().absolute().top(u(6.)).right(u(6.)).child(action))
        .child(
            div()
                .absolute()
                .bottom(u(10.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .when(!always, |d| d.opacity(0.).group_hover("tile", |s| s.opacity(1.)))
                .child(
                    div()
                        .max_w_full()
                        .px(u(10.))
                        .py(u(3.))
                        .rounded_full()
                        .bg(alpha(p.bg, 0.85))
                        .text_size(u(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .truncate()
                        .child(name),
                ),
        )
        .into_any_element()
}

fn tile_btn(id: String, ic: &str, tip: &str, danger: bool, on_click: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> gpui::Stateful<Div> {
    kit::icon_btn(id, ic, tip.to_string(), danger, move |_, w, cx| {
        cx.stop_propagation();
        on_click(w, cx);
    }, cx)
    .size(u(28.))
    .opacity(0.)
    .group_hover("tile", |s| s.opacity(1.))
}

/// Measured width of the tile grid in design units (the CSS grid's auto-fill needs it).
fn tiles(width: &Rc<Cell<f32>>, items: Vec<AnyElement>) -> Div {
    let w = width.get();
    let cols = (((w + 14.0) / 164.0).floor() as u16).max(1);
    let cell = width.clone();
    div()
        .relative()
        .w_full()
        .grid()
        .grid_cols(cols)
        .gap(u(14.))
        .pb(u(16.))
        .child(
            canvas(move |b, window, _| {
                let w = f32::from(b.size.width) / (f32::from(window.rem_size()) / 16.0);
                if (w - cell.get()).abs() > 0.5 { cell.set(w); window.request_animation_frame(); }
            }, |_, _, _, _| {})
            .absolute()
            .inset_0()
            .size_full(),
        )
        .children(items)
}

// ---------- the page ----------

struct Page {
    xin: Entity<TextInput>,
    yin: Entity<TextInput>,
    focus: (bool, bool),
    cat: SharedString,
    pick: Option<usize>,
    width: Rc<Cell<f32>>,
    designer: Entity<Designer>,
    bar: Entity<Bar>,
    msg: Say,
}

impl Says for Page {
    fn say_mut(&mut self) -> &mut Say { &mut self.msg }
}

#[derive(Clone)]
struct MonitorDrag;

impl Page {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let xin = cx.new(|cx| TextInput::new(cx, ""));
        let yin = cx.new(|cx| TextInput::new(cx, ""));
        for (input, is_x) in [(&xin, true), (&yin, false)] {
            cx.subscribe_in(input, window, move |this, _, e, window, cx| {
                if let InputEvent::Enter = e { this.exact(is_x, cx); window.blur(cx); }
            })
            .detach();
        }
        Page { xin, yin, focus: (false, false), cat: "All".into(), pick: None, width: Rc::new(Cell::new(600.)), designer: cx.new(|cx| Designer::new(window, cx)), bar: cx.new(Bar::new), msg: Say::default() }
    }

    /// Applies the Exact pixel field (on Enter or when it loses focus).
    fn exact(&mut self, is_x: bool, cx: &mut Context<Self>) {
        let input = if is_x { &self.xin } else { &self.yin };
        let Ok(v) = input.read(cx).text().trim().parse::<f64>() else { return };
        let (px_, py) = point_of(Store::get(cx));
        let (x, y) = if is_x { (v, py) } else { (px_, v) };
        move_to(x, y);
    }

    fn library(&mut self, s: &Value, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let on = s["xh"]["on"] == true;
        let this = cx.entity().downgrade();
        let opts: Vec<(&str, &str, Option<&str>)> = CATS.iter().map(|c| (*c, *c, None)).collect();
        let chips = kit::seg("xh-chips", &self.cat, &opts, true, move |v, _, cx| {
            let v: SharedString = v.to_string().into();
            kit::reset_appear("view:xt:", cx);
            let _ = this.update(cx, |t, cx| { t.cat = v; cx.notify(); });
        }, window, cx);
        let mut items = vec![];
        for (n, (i, l)) in LIB.iter().enumerate().filter(|(_, l)| self.cat == "All" || l.0 == self.cat.as_ref()).enumerate() {
            let a = stagger(format!("view:xt:{}:{n}", self.cat), n, window, cx);
            let this = cx.entity().downgrade();
            let apply = move |cx: &mut App| {
                let mut v = LIB_CFG[i].0.clone();
                v["on"] = json!(true);
                backend::cmd(json!({"cmd": "xhset", "v": v}));
                let _ = this.update(cx, |t, cx| { t.pick = Some(i); cx.notify(); });
            };
            let apply = Rc::new(apply);
            let save = { let apply = apply.clone(); let name = l.1; tile_btn(format!("xs{i}"), "bookmark", "Save to My crosshairs", false, move |_, cx| { apply(cx); backend::cmd(json!({"cmd": "xhsave", "name": name})); }, cx) };
            items.push(tile(format!("xt{i}").into(), pix(&LIB_CFG[i].1, 2, window), l.1.into(), self.pick == Some(i) && on, a, save.into_any_element(), false, move |_, cx| apply(cx), cx));
        }
        div().child(div().mb(u(18.)).child(chips)).child(tiles(&self.width, items))
    }

    fn saved(&mut self, s: &Value, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = Palette::get(cx);
        let list: Vec<(String, Xh)> = s["xhSaved"].as_array().into_iter().flatten().map(|x| (x["name"].as_str().unwrap_or("").to_string(), xh_of(&x["cfg"]))).collect();
        let msg = self.msg.0.clone().map(|m| kit::msg("xh-saved", m, window, cx).mt(u(-6.)).mb(u(16.)));
        let body = if list.is_empty() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(u(6.))
                .py(u(80.))
                .text_color(p.mute)
                .child(icon("bookmark", 28.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .text_color(p.dim)
                        .line_height(relative(1.7))
                        .child("No saved crosshairs yet.")
                        .child("Make one in the Designer, bookmark one from the Library, or import a code with Import above."),
                )
        } else {
            let items = list.iter().enumerate().map(|(i, (name, x))| {
                let a = stagger(format!("view:xs:{i}"), i, window, cx);
                let this = cx.entity().downgrade();
                let share_btn = { let (this, name) = (this.clone(), name.clone()); tile_btn(format!("xsh{i}"), "share", "Copy a share code", false, move |_, cx| { let _ = this.update(cx, |t, cx| share(t, Some(i), "", &name, cx)); }, cx) };
                let del = {
                    let name = name.clone();
                    tile_btn(format!("xdel{i}"), "trash", "Delete", true, move |w, cx| {
                        let rx = w.prompt(PromptLevel::Warning, &format!("Delete \"{name}\"?"), None, &["Delete", "Cancel"], cx);
                        cx.spawn(async move |_| { if rx.await == Ok(0) { backend::cmd(json!({"cmd": "xhdel", "index": i})); } }).detach();
                    }, cx)
                };
                let acts = div().flex().gap(u(2.)).child(share_btn).child(del).into_any_element();
                tile(format!("xst{i}").into(), pix(x, 2, window), name.clone(), false, a, acts, true, move |_, _| backend::cmd(json!({"cmd": "xhload", "index": i})), cx)
            }).collect();
            tiles(&self.width, items)
        };
        div().children(msg).child(body)
    }

    fn position(&mut self, s: &Value, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = Palette::get(cx);
        let (w, h) = screen(s);
        let (cxp, cyp) = ((w / 2.0).floor(), (h / 2.0).floor());
        let (px_, py) = point_of(s);
        let custom = s["xh"]["pos"] == "custom";

        // Exact pixel fields follow the state unless being edited; leaving one applies it.
        for (is_x, v) in [(true, px_), (false, py)] {
            let input = if is_x { self.xin.clone() } else { self.yin.clone() };
            let focused = input.read(cx).is_focused(window);
            let was = if is_x { &mut self.focus.0 } else { &mut self.focus.1 };
            let left = *was && !focused;
            *was = focused;
            if left { self.exact(is_x, cx); }
            let want = format!("{}", v.round());
            if !focused && input.read(cx).text().as_ref() != want { input.update(cx, |i, cx| i.set_text(want, cx)); }
        }

        let mode = kit::seg("p-mode", if custom { "custom" } else { "center" }, &[("center", "Screen center", None), ("custom", "Custom X / Y", None)], false, |v, _, _| set("pos", json!(v)), window, cx);
        let area: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
        let at = move |pos: gpui::Point<Pixels>, b: Bounds<Pixels>| {
            let fx = ((pos.x - b.left()) / b.size.width).clamp(0.0, 1.0) as f64;
            let fy = ((pos.y - b.top()) / b.size.height).clamp(0.0, 1.0) as f64;
            move_to((fx * w).min(w - 1.0), (fy * h).min(h - 1.0));
        };
        let monitor = div()
            .id("monitor")
            .relative()
            .w(u(360.)).flex_none()
            .m(u(16.))
            .rounded(u(14.))
            .overflow_hidden()
            .aspect_ratio((w / h) as f32)
            .cursor(CursorStyle::Crosshair)
            .child(radial(160, (160.0 * h / w) as u32, 0.5, 0.4, mix(rgb(0x14141a), p.acc, 0.1), rgb(0x0b0b0f), 14.))
            .child(canvas({ let area = area.clone(); move |b, _, _| area.set(b) }, |_, _, _, _| {}).absolute().inset_0().size_full())
            .child(div().absolute().left(relative(0.5)).top_0().bottom_0().w(u(1.)).bg(gpui::rgba(0xffffff0f)))
            .child(div().absolute().top(relative(0.5)).left_0().right_0().h(u(1.)).bg(gpui::rgba(0xffffff0f)))
            .child(div().absolute().inset_0().rounded(u(14.)).border_1().border_color(p.line))
            .child(
                div()
                    .absolute()
                    .left(relative((px_ / w) as f32))
                    .top(relative((py / h) as f32))
                    .ml(u(-8.))
                    .mt(u(-8.))
                    .size(u(16.))
                    .rounded_full()
                    .bg(rgb(0xffffff))
                    .border(u(4.))
                    .border_color(p.acc)
                    .shadow(vec![kit::glow(p.acc, 16.)]),
            )
            .child(div().absolute().right(u(12.)).bottom(u(10.)).text_size(u(11.5)).text_color(p.mute).child(format!("{} × {}", w as i64, h as i64)))
            .on_mouse_down(MouseButton::Left, { let area = area.clone(); move |e, _, _| at(e.position, area.get()) })
            .on_drag(MonitorDrag, |_, _, _, cx| cx.new(|_| Blank))
            .on_drag_move::<MonitorDrag>(move |e, _, _| at(e.event.position, e.bounds));

        let off: fn(f64) -> String = |v| format!("{}{v}px", if v > 0.0 { "+" } else { "" });
        let offset = |id: &'static str, v: f64, to: Box<dyn Fn(f64)>, cx: &mut App| {
            kit::slider(id, v.clamp(-200., 200.), SliderOpts { zero: 0., format: off, full: true, bare: true, ..SliderOpts::new(-200., 200., 1.) }, move |v, _, _| to(v), None, cx)
        };
        let xy_field = |label: &'static str, input: &Entity<TextInput>, window: &mut Window, cx: &mut App| {
            div().flex_1().min_w_0().flex().items_center().gap(u(8.)).text_color(p.dim).text_size(u(13.)).child(label).child(div().flex_1().min_w_0().child(kit::field(input, false, window, cx).w_full().h(u(38.))))
        };
        let xy = div().flex().items_center().gap(u(10.)).child(xy_field("X", &self.xin, window, cx)).child(xy_field("Y", &self.yin, window, cx));
        let block = |title: &'static str, c: AnyElement| div().flex().flex_col().gap(u(6.)).child(div().text_size(u(13.)).text_color(p.text).child(title)).child(c);
        let sblock = |title: &'static str, v: f64, c: AnyElement| {
            let changed = v.abs() > 0.5;
            div().flex().flex_col().gap(u(4.)).child(
                div().flex().items_center().justify_between().text_size(u(13.))
                    .child(div().text_color(p.text).child(title))
                    .child(div().px(u(8.)).py(u(2.)).rounded(u(7.)).bg(p.bg).text_color(if changed { p.acc2 } else { p.dim }).font_weight(FontWeight::SEMIBOLD).child(off(v))),
            ).child(c)
        };
        let side = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_between()
            .gap(u(14.))
            .py(u(16.))
            .pr(u(18.))
            .child(sblock("Offset X", px_ - cxp, offset("p-offx", px_ - cxp, Box::new(move |v| move_to(cxp + v, py)), cx).into_any_element()))
            .child(sblock("Offset Y", py - cyp, offset("p-offy", py - cyp, Box::new(move |v| move_to(px_, cyp + v)), cx).into_any_element()))
            .child(block("Exact pixel", xy.into_any_element()))
            .child(kit::button("p-center", "Back to center", Btn::Plain, None, |_, _, _| set("pos", json!("center")), cx));        let rows = vec![
            row("p-mode", "Mode", Some("Most games aim at the exact screen center. Moving a slider switches to Custom"), false, false, mode, window, cx).into_any_element(),
            div().flex().items_stretch().child(monitor.into_any_element()).child(side).into_any_element(),
        ];        div().child(kit::panel("xp-position", "Position", Some("move"), None, window, cx).child(kit::rows(cx).children(rows)))
    }
}

struct Blank;
impl Render for Blank {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn screen(s: &Value) -> (f64, f64) {
    (s["screen"]["w"].as_f64().unwrap_or(1920.).max(1.), s["screen"]["h"].as_f64().unwrap_or(1080.).max(1.))
}

/// Where the crosshair sits, in screen pixels.
fn point_of(s: &Value) -> (f64, f64) {
    let (w, h) = screen(s);
    if s["xh"]["pos"] == "custom" {
        (s["xh"]["x"].as_f64().unwrap_or(0.), s["xh"]["y"].as_f64().unwrap_or(0.))
    } else {
        ((w / 2.0).floor(), (h / 2.0).floor())
    }
}

fn move_to(x: f64, y: f64) {
    backend::cmd(json!({"cmd": "xhset", "v": {"pos": "custom", "x": x.round(), "y": y.round()}}));
}

fn row(id: &str, label: &str, sub: Option<&str>, dim: bool, last: bool, ctl: AnyElement, window: &mut Window, cx: &mut App) -> Div {
    kit::row(id.to_string(), label.to_string(), sub.map(|s| SharedString::from(s.to_string())), dim, last, window, cx).child(kit::ctl(dim).child(ctl))
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = Store::get(cx).clone();
        let body = match super::item(cx).as_str() {
            "saved" => self.saved(&s, window, cx),
            "designer" => div().child(self.designer.clone()),
            "position" => self.position(&s, window, cx),
            _ => self.library(&s, window, cx),
        };
        div().child(self.bar.clone()).child(body)
    }
}

// ---------- the aside ----------

struct Aside {
    ticking: bool,
}

static CLOCK: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The crosshair as the interface sees it plus the pictures of image layers, and a cache key that changes with either.
fn live(s: &Value) -> (Xh, String) {
    let mut x = xh_of(&s["xh"]);
    let mut key = s["xh"].to_string();
    if s["xh"]["layers"].as_array().is_some_and(|a| a.iter().any(|l| l["hasImage"] == true)) {
        let c = core();
        for l in &mut x.layers {
            if let Some(p) = c.xh.layer(l.id).and_then(|c| c.img.clone()) {
                key.push_str(&format!(":{:p}", Arc::as_ptr(&p)));
                l.img = Some(p);
            }
        }
    }
    (x, key)
}

impl Render for Aside {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(cx);
        let s = Store::get(cx).clone();
        let (x, key) = live(&s);
        let prefs = Prefs::get(cx).clone();
        let zoom = match prefs.xh_zoom { 2 => 2, 4 => 4, _ => 1 };
        let bg = if BGS.iter().any(|b| b.0 == prefs.xh_bg) { prefs.xh_bg.clone() } else { "grid".into() };

        let status = if !x.on { "Hidden".to_string() } else if x.pos == "custom" { format!("Custom · {}, {}", x.x.round(), x.y.round()) } else { "Screen center".into() };
        let on_t = kit::tween("xh-hero", if x.on { 1.0 } else { 0.0 }, 200.0, window, cx);
        let hero = div()
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(u(12.))
            .p(u(12.))
            .rounded(u(16.))
            .bg(p.raise)
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(on_t)
                    .rounded(u(16.))
                    .bg(linear_gradient(135., linear_color_stop(mix(p.raise, p.acc, 0.22), 0.), linear_color_stop(mix(p.raise, p.acc, 0.06), 0.6))),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(u(1.))
                    .min_w_0()
                    .child(div().text_size(u(14.)).font_weight(FontWeight::BOLD).child("Crosshair overlay"))
                    .child(div().text_size(u(12.)).text_color(if x.on { p.acc2 } else { p.dim }).child(status)),
            )
            .child(
                div()
                    .id("xh-power")
                    .relative()
                    .flex_none()
                    .size(u(38.))
                    .rounded(u(12.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(mix(p.bg, p.acc, on_t))
                    .text_color(if x.on { rgb(0xffffff) } else { p.dim })
                    .when(x.on, |d| d.shadow(vec![gpui::BoxShadow { color: alpha(p.acc, 0.44).into(), offset: gpui::point(px(0.), px(6.)), blur_radius: px(20.), spread_radius: px(0.), inset: false }]))
                    .when(!x.on, |d| d.hover(|s| s.text_color(p.text)))
                    .on_click(move |_, _, _| set("on", json!(!x.on)))
                    .child(kit::icon_stroke("power", 18., 2.4))
                    .tip("Ctrl+Alt+C"),
            );

        let animated = x.layers.iter().any(crosshair::Layer::live);
        let t = animated.then(|| (CLOCK.elapsed().as_secs_f64() * 30.0).floor() / 30.0);
        if animated && !self.ticking {
            self.ticking = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(33)).await;
                let _ = this.update(cx, |t, cx| { t.ticking = false; cx.notify(); });
            })
            .detach();
        }
        let (image, side) = shot(&x, format!("{key}:{}", t.map_or(-1.0, |t| t * 30.0)), zoom, t);
        let size = px(side as f32 / window.scale_factor());

        let layers = BGS.iter().map(|&(k, _, _)| {
            let a = kit::tween(format!("xh-bg:{k}"), if k == bg { 1.0 } else { 0.0 }, 450.0, window, cx);
            div().absolute().inset_0().opacity(a).child(backdrop(k))
        });
        let preview = div()
            .relative()
            .w_full()
            .h(u(220.))
            .rounded(u(16.))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .children(layers)
            .child(img(image).w(size).h(size).flex_none())
            .child(div().absolute().inset_0().rounded(u(16.)).border_1().border_color(gpui::rgba(0xffffff10)))
            .child(
                div()
                    .absolute()
                    .left(u(10.))
                    .bottom(u(10.))
                    .px(u(9.))
                    .py(u(4.))
                    .rounded(u(8.))
                    .bg(gpui::rgba(0x000000aa))
                    .text_color(p.soft)
                    .text_size(u(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if zoom == 1 { "Actual size".to_string() } else { format!("{zoom}× zoom") }),
            );

        let bg_seg = kit::seg("xh-bg", &bg, BGS, false, |v, _, cx| { let v = v.to_string(); Prefs::update(cx, |p| p.xh_bg = v) }, window, cx);
        let zoom_s = zoom.to_string();
        let zoom_seg = kit::seg("xh-zoom", &zoom_s, &[("1", "Actual", None), ("2", "2×", None), ("4", "4×", None)], false, |v, _, cx| { let z = v.parse().unwrap_or(1); Prefs::update(cx, |p| p.xh_zoom = z) }, window, cx);

        div()
            .flex()
            .flex_col()
            .gap(u(10.))
            .child(hero)
            .child(preview)
            .child(bg_seg)
            .child(zoom_seg)
            .child(layers::list(&s, window, cx))
    }
}
