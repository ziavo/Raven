//! Shared controls. Each mirrors a 1.x component (ui.tsx + styles.css) so pages look the same.

use crate::ui::input::TextInput;
use crate::ui::theme::{alpha, mix, rgb, u, Palette};
use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Div, ElementId, Entity, FontWeight, Global, Hsla, ImageSource,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Render, RenderOnce, Rgba, SharedString,
    StatefulInteractiveElement, Styled, Window, Bounds, canvas, div, img, point, px, relative,
};
use gpui::prelude::*;
use std::collections::HashMap;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

// ---------- icons ----------

const PATHS: &[(&str, &str)] = &[
    ("sun", r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>"#),
    ("eye", r#"<path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/>"#),
    ("temp", r#"<path d="M14 14.8V5a2 2 0 0 0-4 0v9.8a4 4 0 1 0 4 0Z"/>"#),
    ("rgb", r#"<circle cx="9" cy="9" r="5"/><circle cx="15" cy="9" r="5"/><circle cx="12" cy="15" r="5"/>"#),
    ("target", r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/><path d="M12 1v4M12 19v4M1 12h4M19 12h4"/>"#),
    ("grid", r#"<rect x="3" y="3" width="7" height="7" rx="2"/><rect x="14" y="3" width="7" height="7" rx="2"/><rect x="3" y="14" width="7" height="7" rx="2"/><rect x="14" y="14" width="7" height="7" rx="2"/>"#),
    ("bookmark", r#"<path d="M6 3h12v18l-6-4-6 4Z"/>"#),
    ("pen", r#"<path d="M4 20h4L19 9l-4-4L4 16v4Z"/><path d="m13.5 6.5 4 4"/>"#),
    ("move", r#"<path d="M12 3v18M3 12h18M12 3l-3 3M12 3l3 3M12 21l-3-3M12 21l3-3M3 12l3-3M3 12l3 3M21 12l-3-3M21 12l-3 3"/>"#),
    ("cube", r#"<path d="m12 2 9 5v10l-9 5-9-5V7Z"/><path d="m3 7 9 5 9-5M12 12v10"/>"#),
    ("flag", r#"<path d="M5 21V4M5 4h11l-2 4 2 4H5"/>"#),
    ("bolt", r#"<path d="M13 2 4 14h7l-1 8 9-12h-7Z"/>"#),
    ("key", r#"<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10"/>"#),
    ("cog", r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1Z"/>"#),
    ("download", r#"<path d="M12 3v12M7 10l5 5 5-5M5 21h14"/>"#),
    ("share", r#"<path d="M12 15V3M7 8l5-5 5 5M5 14v5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-5"/>"#),
    ("sidebar", r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>"#),
    ("panel", r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>"#),
    ("search", r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>"#),
    ("arrow", r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#),
    ("chev", r#"<path d="m9 6 6 6-6 6"/>"#),
    ("reset", r#"<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/>"#),
    ("power", r#"<path d="M12 3v8"/><path d="M6.3 6.8a8 8 0 1 0 11.4 0"/>"#),
    ("plus", r#"<path d="M12 5v14M5 12h14"/>"#),
    ("x", r#"<path d="M6 6l12 12M18 6 6 18"/>"#),
    ("trash", r#"<path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"/>"#),
    ("check", r#"<path d="m5 12 5 5L20 7"/>"#),
    ("line", r#"<path d="M4 12h6M14 12h6M12 4v6M12 14v6"/>"#),
    ("dot", r#"<circle cx="12" cy="12" r="3"/>"#),
    ("ring", r#"<circle cx="12" cy="12" r="8"/>"#),
    ("square", r#"<rect x="4" y="4" width="16" height="16" rx="3"/>"#),
    ("min", r#"<path d="M5 12h14"/>"#),
    ("max", r#"<rect x="5" y="5" width="14" height="14" rx="3"/>"#),
];

static ICONS: LazyLock<Mutex<HashMap<(String, u32), &'static [u8]>>> = LazyLock::new(Default::default);

fn icon_bytes(name: &str, stroke: f32) -> &'static [u8] {
    let key = (name.to_string(), (stroke * 10.0) as u32);
    let mut map = ICONS.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(key).or_insert_with(|| {
        let body = PATHS.iter().find(|p| p.0 == name).map_or("", |p| p.1);
        let s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#);
        Box::leak(s.into_bytes().into_boxed_slice())
    })
}

/// Stroke icon from the 1.x set, drawn in the inherited text colour (so parent hover colours apply).
/// `.text_color(..)` on the result sets it explicitly.
pub fn icon(name: &str, size: f32) -> Div {
    icon_stroke(name, size, 2.0)
}

pub fn icon_stroke(name: &str, size: f32, stroke: f32) -> Div {
    let data = icon_bytes(name, stroke);
    let path: SharedString = format!("icon:{name}:{stroke}").into();
    div().flex_none().size(u(size)).child(
        canvas(|_, _, _| {}, move |bounds, _, window, cx| {
            let color = window.text_style().color;
            let _ = window.paint_svg(bounds, path.clone(), Some(data), gpui::TransformationMatrix::unit(), color, cx);
        })
        .size_full(),
    )
}

const MARK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 30"><defs><linearGradient id="rv" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#b3a8ff"/><stop offset="1" stop-color="#6450ff"/></linearGradient></defs><path d="M3 27c1-9 5-16 11-20 4-3 9-4 13-2l11 4-9 3c-1 6-5 11-11 13l-4 4-2-3-5 4-1-4Z" fill="url(#rv)"/><circle cx="22" cy="10" r="2.4" fill="#101014"/></svg>"##;

static MARK_IMG: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Svg, MARK.as_bytes().to_vec())));

/// The Raven logo in full colour.
pub fn raven_mark(width: f32) -> impl IntoElement {
    img(ImageSource::Image(MARK_IMG.clone())).w(u(width)).h(u(width * 0.75)).flex_none()
}

// ---------- motion ----------

struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    ms: f32,
}

#[derive(Default)]
pub struct Tweens(HashMap<SharedString, Tween>);
impl Global for Tweens {}

/// Ease used everywhere: `cubic-bezier(.2, .8, .2, 1)`, close to an ease-out cubic. No overshoot.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

impl Tween {
    fn at(&self, now: Instant) -> f32 {
        if self.ms <= 0.0 { return self.to; }
        let t = now.duration_since(self.start).as_secs_f32() * 1000.0 / self.ms;
        if t >= 1.0 { self.to } else { self.from + (self.to - self.from) * ease(t) }
    }
}

/// A value that glides to `target` over `ms`, like a CSS transition. Snaps on first sight and when
/// animations are off. Keep `key` unique per on-screen control.
pub fn tween(key: impl Into<SharedString>, target: f32, ms: f32, window: &mut Window, cx: &mut App) -> f32 {
    let ms = if Palette::get(cx).motion { ms } else { 0.0 };
    let now = Instant::now();
    let map = &mut cx.global_mut::<Tweens>().0;
    let t = map.entry(key.into()).or_insert(Tween { from: target, to: target, start: now, ms: 0.0 });
    if (t.to - target).abs() > f32::EPSILON {
        *t = Tween { from: t.at(now), to: target, start: now, ms };
    }
    let v = t.at(now);
    if (v - t.to).abs() > f32::EPSILON { window.request_animation_frame(); }
    v
}

/// 0 → 1 over `ms` from the first time `key` is seen. For entrance fades of pages, panels and messages.
pub fn appear(key: impl Into<SharedString>, ms: f32, window: &mut Window, cx: &mut App) -> f32 {
    let key: SharedString = key.into();
    let fresh = !cx.global::<Tweens>().0.contains_key(&key);
    if fresh {
        let ms = if Palette::get(cx).motion { ms } else { 0.0 };
        cx.global_mut::<Tweens>().0.insert(key.clone(), Tween { from: 0.0, to: 1.0, start: Instant::now(), ms });
    }
    tween(key, 1.0, ms, window, cx)
}

/// Forgets entrance animations whose key starts with `prefix`, so they play again next time.
pub fn reset_appear(prefix: &str, cx: &mut App) {
    cx.global_mut::<Tweens>().0.retain(|k, _| !k.starts_with(prefix));
}

// ---------- search highlight ----------

/// Row id that search jumped to, with when. Rows with that id glow for 1.4 s.
#[derive(Default)]
pub struct Flash(pub Option<(SharedString, Instant)>);
impl Global for Flash {}

fn flash_amount(id: &str, window: &mut Window, cx: &mut App) -> f32 {
    let Some((fid, at)) = &cx.global::<Flash>().0 else { return 0.0 };
    if fid.as_ref() != id { return 0.0; }
    let t = at.elapsed().as_secs_f32() / 1.4;
    if t >= 1.0 { return 0.0; }
    window.request_animation_frame();
    if t < 0.4 { 1.0 } else { 1.0 - ease((t - 0.4) / 0.6) }
}

// ---------- tooltip ----------

#[derive(Default)]
struct TipHot(Option<SharedString>);
impl Global for TipHot {}

#[derive(IntoElement)]
struct TipBox(SharedString, SharedString, bool);

impl RenderOnce for TipBox {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Palette::get(cx);
        let ink = if p.light { rgb(0) } else { rgb(0xffffff) };
        let on = cx.try_global::<TipHot>().is_some_and(|h| h.0.as_ref() == Some(&self.0));
        div()
            .absolute()
            .when(self.2, |d| d.bottom(relative(1.)).mb(u(8.)))
            .when(!self.2, |d| d.top(relative(1.)).mt(u(8.)))
            .left_0()
            .w_full()
            .flex()
            .justify_center()
            .when(!on, |d| d.invisible())
            .child(
                div()
                    .max_w(u(260.))
                    .px(u(10.))
                    .py(u(6.))
                    .rounded(u(9.))
                    .bg(mix(p.bg, ink, 0.16))
                    .border_1()
                    .border_color(mix(p.bg, ink, 0.22))
                    .text_color(p.text)
                    .text_size(u(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_center()
                    .shadow(vec![shadow(0., 8., 24., 0x00000070)])
                    .child(self.1),
            )
    }
}

/// Instant tooltip like the 1.x one: centred under the element, 8 px away, never under the cursor.
/// The element needs an id.
pub trait Tooltipped: StatefulInteractiveElement + ParentElement + Styled + Sized {
    fn tip(self, text: impl Into<SharedString>) -> Self {
        self.tip_at(text, false)
    }

    /// `up` puts the tooltip above the element, for controls at the bottom of the window.
    fn tip_at(mut self, text: impl Into<SharedString>, up: bool) -> Self {
        let key: SharedString = format!("{:?}", self.interactivity().element_id).into();
        let k2 = key.clone();
        self.on_hover(move |h, window, cx| {
            let hot = cx.default_global::<TipHot>();
            let now = if *h { Some(k2.clone()) } else if hot.0.as_ref() == Some(&k2) { None } else { hot.0.clone() };
            if hot.0 != now {
                hot.0 = now;
                window.refresh();
            }
        })
        .child(gpui::deferred(TipBox(key, text.into(), up)).with_priority(100))
    }
}

impl<T: StatefulInteractiveElement + ParentElement + Styled + Sized> Tooltipped for T {}

// ---------- small helpers ----------

pub fn shadow(x: f32, y: f32, blur: f32, rgba: u32) -> BoxShadow {
    BoxShadow { color: Hsla::from(gpui::rgba(rgba)), offset: point(px(x), px(y)), blur_radius: px(blur), spread_radius: px(0.), inset: false }
}

pub fn glow(c: Rgba, blur: f32) -> BoxShadow {
    BoxShadow { color: c.into(), offset: point(px(0.), px(0.)), blur_radius: px(blur), spread_radius: px(0.), inset: false }
}

type OnBool = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type OnF64 = Rc<dyn Fn(f64, &mut Window, &mut App)>;
type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

// ---------- toggle ----------

/// On/off switch: 46×26 track, knob slides and stretches while pressed.
pub fn toggle(id: impl Into<SharedString>, on: bool, disabled: bool, on_change: impl Fn(bool, &mut Window, &mut App) + 'static, window: &mut Window, cx: &mut App) -> AnyElement {
    let id: SharedString = id.into();
    let p = Palette::get(cx);
    let t = tween(format!("tg:{id}"), if on { 1.0 } else { 0.0 }, 220.0, window, cx);
    let f: OnBool = Rc::new(on_change);
    let knob = mix(p.mute, p.acc, t);
    div()
        .id(ElementId::Name(format!("tg:{id}").into()))
        .flex_none()
        .relative()
        .w(u(46.))
        .h(u(26.))
        .rounded_full()
        .bg(mix(p.bg, mix(p.bg, p.acc, 0.2), t))
        .border_1()
        .border_color(alpha(p.line, 1.0 - t))
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| {
            d.cursor_pointer().on_click(move |_, w, cx| f(!on, w, cx))
        })
        .child(
            div()
                .absolute()
                .top(u(3.))
                .left(u(3. + 20. * t))
                .size(u(18.))
                .rounded_full()
                .bg(knob)
                .when(t > 0.01, |d| d.shadow(vec![glow(alpha(p.acc, t), 12.)])),
        )
        .into_any_element()
}

// ---------- slider ----------

#[derive(Clone)]
struct SliderDrag(SharedString);

struct Nothing;
impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}

pub struct SliderOpts {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// Neutral point: the fill grows from here, so bipolar sliders fill left or right.
    pub zero: f64,
    pub color: Option<Rgba>,
    pub format: fn(f64) -> String,
    pub full: bool,
    pub bare: bool,
}

impl SliderOpts {
    pub fn new(min: f64, max: f64, step: f64) -> Self {
        SliderOpts { min, max, step, zero: min, color: None, format: |v| format!("{v}"), full: false, bare: false }
    }
}

fn snap(v: f64, o: &SliderOpts) -> f64 {
    let s = ((v - o.min) / o.step).round() * o.step + o.min;
    (s.clamp(o.min, o.max) * 1e6).round() / 1e6
}

/// Value readout plus a track with a white thumb. Click or drag to set; double-click resets.
pub fn slider(
    id: impl Into<SharedString>, value: f64, o: SliderOpts,
    on_change: impl Fn(f64, &mut Window, &mut App) + 'static,
    on_reset: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    cx: &mut App,
) -> AnyElement {
    let id: SharedString = id.into();
    let p = Palette::get(cx);
    let c = o.color.unwrap_or(p.acc);
    let pct = |x: f64| ((x - o.min) / (o.max - o.min)).clamp(0.0, 1.0) as f32;
    let (a, b) = (pct(value).min(pct(o.zero)), pct(value).max(pct(o.zero)));
    let pv = pct(value);
    let changed = (value - o.zero).abs() > 1e-9;
    let text = (o.format)(value);
    let full = o.full;
    let bare = o.bare;
    let zero_at = pct(o.zero);
    let padr = if bare { u(8.) } else { gpui::rems(0.) };
    let o = Rc::new(o);
    let f: OnF64 = Rc::new(on_change);
    let pick: Rc<dyn Fn(Pixels, Bounds<Pixels>, &mut Window, &mut App)> = Rc::new(move |x, bounds, w, cx| {
        let pad = padr.to_pixels(w.rem_size());
        let t = ((x - bounds.left() - pad) / (bounds.size.width - pad * 2.0)).clamp(0.0, 1.0) as f64;
        f(snap(o.min + t * (o.max - o.min), &o), w, cx);
    });
    let area: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
    let track_id = SharedString::from(format!("sl:{id}"));
    div()
        .flex()
        .items_center()
        .gap(u(16.))
        .when(full, |d| d.w_full())
        .when(!full, |d| d.w(u(330.)))
        .max_w_full()
        .when(!bare, |d| d.child(
            div()
                .min_w(u(52.))
                .flex()
                .justify_end()
                .text_size(u(13.5))
                .text_color(if changed { p.text } else { p.dim })
                .when(changed, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(text),
        ))
        .child(
            div()
                .id(ElementId::Name(track_id.clone()))
                .flex_1()
                .h(u(22.))
                .relative()
                .cursor_pointer()
                .child(canvas({ let area = area.clone(); move |bounds, _, _| area.set(bounds) }, |_, _, _, _| {}).absolute().size_full())
                .on_mouse_down(MouseButton::Left, { let (pick, area) = (pick.clone(), area.clone()); move |e, w, cx| pick(e.position.x, area.get(), w, cx) })
                .on_drag(SliderDrag(track_id.clone()), |_, _, _, cx| cx.new(|_| Nothing))
                .on_drag_move::<SliderDrag>({
                    let track_id = track_id.clone();
                    move |e, w, cx| {
                        if e.drag(cx).0 == track_id { pick(e.event.position.x, e.bounds, w, cx); }
                    }
                })
                .on_click(move |e, w, cx| {
                    if e.click_count() == 2 && let Some(r) = &on_reset { r(w, cx); }
                })
                .child(div().absolute().left_0().right_0().top(u(if bare { 9. } else { 8. })).h(u(if bare { 4. } else { 6. })).rounded_full().bg(if bare { mix(p.raise, rgb(0xffffff), 0.1) } else { p.line }))
                .child(
                    div()
                        .absolute()
                        .left(padr)
                        .right(padr)
                        .top_0()
                        .bottom_0()
                        .child(div().absolute().left(relative(a)).w(relative(b - a)).top(u(if bare { 9. } else { 8. })).h(u(if bare { 4. } else { 6. })).rounded_full().bg(c))
                        .when(bare && a <= 0.0 && b > 0.0, |d| d.child(div().absolute().left(-padr).w(padr).top(u(9.)).h(u(4.)).rounded_l_full().bg(c)))
                        .when(bare && b >= 1.0 && a < 1.0, |d| d.child(div().absolute().right(-padr).w(padr).top(u(9.)).h(u(4.)).rounded_r_full().bg(c)))
                        .when(bare && zero_at > 0.0 && zero_at < 1.0, |d| d.child(div().absolute().left(relative(zero_at)).top(u(5.)).w(u(2.)).h(u(12.)).ml(u(-1.)).rounded_full().bg(alpha(rgb(0xffffff), 0.28))))
                        .child(
                            div()
                                .absolute()
                                .top(u(if bare { 3. } else { 2. }))
                                .left(relative(pv))
                                .ml(u(if bare { -8. } else { -9. }))
                                .size(u(if bare { 16. } else { 18. }))
                                .rounded_full()
                                .bg(rgb(0xffffff))
                                .border(u(if bare { 3. } else { 4. }))
                                .border_color(c)
                                .shadow(vec![shadow(0., 2., 10., 0x00000099)]),
                        ),
                ),
        )
        .into_any_element()
}

/// A slider as a full-width row: name and value chip on one line, the hint under the name, the track under that.
pub fn slider_row(
    id: impl Into<SharedString>, label: impl Into<SharedString>, sub: Option<SharedString>, value: f64, mut o: SliderOpts, last: bool,
    on_change: impl Fn(f64, &mut Window, &mut App) + 'static, on_reset: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    window: &mut Window, cx: &mut App,
) -> Div {
    let id: SharedString = id.into();
    let p = Palette::get(cx);
    let fl = flash_amount(&id, window, cx);
    let changed = (value - o.zero).abs() > 1e-9;
    let text = (o.format)(value);
    let chip = o.color.map_or(p.acc2, |c| mix(c, rgb(0xffffff), 0.25));
    o.full = true;
    o.bare = true;
    div()
        .flex()
        .flex_col()
        .gap(u(2.))
        .px(u(16.))
        .pt(u(11.))
        .pb(u(7.))
        .when(!last, |d| d.border_b_1().border_color(p.line))
        .when(fl > 0.0, |d| d.bg(alpha(p.acc, 0.18 * fl)))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(u(12.))
                .child(div().text_size(u(14.)).text_color(p.text).child(label.into()))
                .child(
                    div()
                        .min_w(u(54.))
                        .flex()
                        .justify_center()
                        .px(u(8.))
                        .py(u(2.))
                        .rounded(u(7.))
                        .text_size(u(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(if changed { alpha(chip, 0.14) } else { p.bg })
                        .text_color(if changed { chip } else { p.dim })
                        .child(text),
                ),
        )
        .when_some(sub, |d, s| d.child(div().text_size(u(12.5)).line_height(u(18.)).text_color(p.dim).child(s)))
        .child(slider(id, value, o, on_change, on_reset, cx))
}
// ---------- segmented control / tabs ----------

static SEG_MEAS: LazyLock<Mutex<HashMap<String, (f32, f32)>>> = LazyLock::new(Default::default);

/// Records where its parent was laid out (x, width) so the small seg pill can fit each label.
fn measure(key: String) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, _, _| {
            SEG_MEAS.lock().unwrap().insert(key.clone(), (f32::from(b.origin.x), f32::from(b.size.width)));
        },
    )
    .absolute()
    .size_full()
}

/// Options are (value, label, optional icon). Equal-width segments with a pill that slides to the
/// active one. `big` is the full-width tab bar style (Crosshair tabs, chips).
pub fn seg(
    id: impl Into<SharedString>, value: &str, options: &[(&str, &str, Option<&str>)], big: bool,
    on_change: impl Fn(&str, &mut Window, &mut App) + 'static, window: &mut Window, cx: &mut App,
) -> AnyElement {
    let id: SharedString = id.into();
    let p = Palette::get(cx);
    let idx = options.iter().position(|o| o.0 == value).map(|i| i as f32);
    let f: Rc<dyn Fn(&str, &mut Window, &mut App)> = Rc::new(on_change);
    let pad = if big { 5. } else { 3. };
    div()
        .flex()
        .relative()
        .when(big, |d| d.w_full())
        .p(u(pad))
        .gap(u(3.))
        .rounded(u(if big { 16. } else { 12. }))
        .bg(if big { p.panel } else { p.bg })
        .when(!big, |d| d.border_1().border_color(p.line))
        .child(measure(format!("{id}:c")))
        .when(idx.is_some(), |d| {
            let i = idx.unwrap_or(0.0) as usize;
            let m = SEG_MEAS.lock().unwrap();
            let (c, o) = (m.get(&format!("{id}:c")).copied(), m.get(&format!("{id}:{i}")).copied());
            drop(m);
            let Some(((cx0, _), (ox, ow))) = c.zip(o) else { window.request_animation_frame(); return d };
            let left = tween(format!("segx:{id}"), ox - cx0 + pad, 320.0, window, cx);
            let wid = tween(format!("segw:{id}"), ow, 320.0, window, cx);
            d.child(
                div()
                    .absolute()
                    .top(u(pad))
                    .bottom(u(pad))
                    .left(px(left))
                    .w(px(wid))
                    .child(
                        div()
                            .size_full()
                            .rounded(u(if big { 11. } else { 9. }))
                            .bg(if big { p.acc } else { p.hover })
                            .shadow(if big { vec![glow(alpha(p.acc, 0.2), 12.)] } else { vec![shadow(0., 2., 8., 0x00000066)] }),
                    ),
            )
        })        .children(options.iter().enumerate().map(|(k, &(v, label, ic))| {
            let on = v == value;
            let f = f.clone();
            let v2: SharedString = v.to_string().into();
            div()
                .id(ElementId::Name(format!("seg:{id}:{v}").into()))
                .when(big, |d| d.flex_1())
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .gap(u(9.))
                .px(u(14.))
                .py(u(if big { 11. } else { 7. }))
                .rounded(u(9.))
                .text_size(u(if big { 13.5 } else { 13. }))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if on { if big { rgb(0xffffff) } else { p.text } } else { p.dim })
                .when(!on, |d| d.hover(|s| s.text_color(p.text)))
                .cursor_pointer()
                .whitespace_nowrap()
                .on_click(move |_, w, cx| f(&v2, w, cx))
                .child(measure(format!("{id}:{k}")))
                .when_some(ic, |d, ic| d.child(icon(ic, 16.)))
                .child(label.to_string())
        }))
        .into_any_element()
}

// ---------- buttons ----------

#[derive(Clone, Copy, PartialEq)]
pub enum Btn {
    Plain,
    Solid,
    Accent,
}

/// 38 px rounded button. `Solid` is the accent call to action.
pub fn button(id: impl Into<SharedString>, label: impl Into<SharedString>, kind: Btn, ic: Option<&str>, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, cx: &App) -> gpui::Stateful<Div> {
    let p = Palette::get(cx);
    let (bg, fg, hover) = match kind {
        Btn::Plain => (p.hover, p.soft, p.btn_hover),
        Btn::Solid => (p.acc, rgb(0xffffff), mix(p.acc, rgb(0xffffff), 0.15)),
        Btn::Accent => (alpha(p.acc, 0.14), p.acc2, alpha(p.acc, 0.22)),
    };
    let f: OnClick = Rc::new(on_click);
    div()
        .id(ElementId::Name(format!("btn:{}", id.into()).into()))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(u(8.))
        .h(u(38.))
        .px(u(16.))
        .rounded(u(12.))
        .bg(bg)
        .text_color(fg)
        .text_size(u(13.5))
        .whitespace_nowrap()
        .when(kind == Btn::Solid, |d| d.font_weight(FontWeight::SEMIBOLD).shadow(vec![BoxShadow { color: alpha(p.acc, 0.25).into(), offset: point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.), inset: false }]))
        .cursor_pointer()
        .hover(move |s| s.bg(hover).text_color(if kind == Btn::Plain { p.text } else { fg }))
        .on_click(move |e, w, cx| f(e, w, cx))
        .when_some(ic, |d, ic| d.child(icon(ic, 16.)))
        .child(label.into())
}

/// 30 px square icon button with an instant tooltip.
pub fn icon_btn(id: impl Into<SharedString>, ic: &str, tip: impl Into<SharedString>, danger: bool, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, cx: &App) -> gpui::Stateful<Div> {
    let p = Palette::get(cx);
    div()
        .id(ElementId::Name(format!("ib:{}", id.into()).into()))
        .flex_none()
        .size(u(30.))
        .rounded(u(9.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(p.dim)
        .cursor_pointer()
        .hover(move |s| s.bg(p.hover).text_color(if danger { p.bad } else { p.text }))
        .on_click(on_click)
        .child(icon(ic, 16.))
        .tip(tip)
}

// ---------- panels and rows ----------

/// Rounded panel with a header (icon chip, title, optional actions) and an inset rows block.
pub fn panel(id: impl Into<SharedString>, title: impl Into<SharedString>, ic: Option<&str>, actions: Option<AnyElement>, window: &mut Window, cx: &mut App) -> Div {
    let id: SharedString = id.into();
    let p = Palette::get(cx);
    let a = appear(format!("view:pn:{id}"), 400.0, window, cx);
    div()
        .bg(p.panel)
        .rounded(u(18.))
        .mb(u(12.))
        .overflow_hidden()
        .opacity(a)
        .mt(u(8.0 * (1.0 - a)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(u(12.))
                .pt(u(12.))
                .pb(u(8.))
                .pl(u(8.))
                .pr(u(8.))
                .when_some(ic, |d, ic| {
                    d.child(div().size(u(30.)).rounded(u(10.)).bg(alpha(p.acc, 0.12)).text_color(p.acc2).flex().items_center().justify_center().child(icon(ic, 16.)))
                })
                .child(div().text_size(u(15.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title.into()))
                .child(div().flex_1())
                .children(actions),
        )
}

/// The inset block that holds rows inside a panel.
pub fn rows(cx: &App) -> Div {
    let p = Palette::get(cx);
    div().mx(u(8.)).mb(u(8.)).bg(p.raise).rounded(u(14.)).overflow_hidden()
}

/// Label + sub text on the left, a control on the right. `id` lets search jump here.
pub fn row(id: impl Into<SharedString>, label: impl Into<SharedString>, sub: Option<SharedString>, dim: bool, last: bool, window: &mut Window, cx: &mut App) -> Div {
    let id: SharedString = id.into();
    let p = Palette::get(cx);
    let fl = flash_amount(&id, window, cx);
    div()
        .flex()
        .items_center()
        .gap(u(24.))
        .min_h(u(50.))
        .px(u(16.))
        .py(u(6.))
        .when(!last, |d| d.border_b_1().border_color(p.line))
        .when(fl > 0.0, |d| d.bg(alpha(p.acc, 0.18 * fl)))
        .child(
            div()
                .flex_1()
                .min_w(u(150.))
                .flex()
                .flex_col()
                .gap(u(2.))
                .child(div().text_size(u(14.)).text_color(if dim { p.mute } else { p.text }).child(label.into()))
                .when_some(sub, |d, s| d.child(div().text_size(u(12.5)).text_color(if dim { p.mute } else { p.dim }).child(s))),
        )
}

/// Right-hand control slot of a row (dimmed rows fade their control).
pub fn ctl(dim: bool) -> Div {
    div().flex_shrink(1.).min_w_0().flex().items_center().justify_end().gap(u(10.)).when(dim, |d| d.opacity(0.45))
}

/// Accent-tinted message line that fades in, e.g. "Copied the code".
pub fn msg(key: impl Into<SharedString>, text: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> Div {
    let text: SharedString = text.into();
    let p = Palette::get(cx);
    let a = appear(format!("msg:{}:{}", key.into(), text), 300.0, window, cx);
    div()
        .px(u(12.))
        .py(u(9.))
        .rounded(u(10.))
        .bg(alpha(p.acc, 0.12))
        .text_color(p.acc2)
        .text_size(u(12.5))
        .opacity(a)
        .mt(u(-4.0 * (1.0 - a)))
        .child(text)
}

/// Text field frame around a `TextInput`: 40 px, inset border, accent ring when focused.
pub fn field(input: &Entity<TextInput>, mono: bool, window: &Window, cx: &App) -> Div {
    let p = Palette::get(cx);
    let focused = input.read(cx).is_focused(window);
    div()
        .flex()
        .items_center()
        .h(u(40.))
        .px(u(14.))
        .rounded(u(12.))
        .bg(p.bg)
        .border_1()
        .border_color(if focused { alpha(p.acc, 0.67) } else { p.line })
        .text_color(p.text)
        .text_size(u(if mono { 12.5 } else { 14. }))
        .when(mono, |d| d.font_family("Cascadia Mono"))
        .child(input.clone())
}

/// Small uppercase section label (sidebar "MENU", aside "OUTPUT CURVE", list group names).
pub fn label(text: impl Into<SharedString>, cx: &App) -> Div {
    let p = Palette::get(cx);
    div().text_size(u(11.)).font_weight(FontWeight::SEMIBOLD).text_color(p.mute).child(text.into().to_uppercase())
}

/// Lets plain components be used as children without boxing at the call site.
pub fn any(e: impl IntoElement) -> AnyElement {
    e.into_any_element()
}
