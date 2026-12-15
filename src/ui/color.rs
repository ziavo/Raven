//! Colour picker: a swatch that opens a popover with a saturation/value square, a hue bar and a hex field.

use crate::ui::input::{InputEvent, TextInput};
use crate::ui::kit::{self, shadow};
use crate::ui::theme::{alpha, rgb, u, Palette};
use gpui::{
    anchored, canvas, deferred, div, hsla, linear_color_stop, linear_gradient, point, prelude::*, px, AnyElement, Anchor,
    App, Bounds, Context, ElementId, Entity, MouseButton, PathBuilder, Pixels, Render, SharedString, Subscription, Window,
};
use std::cell::Cell;
use std::rc::Rc;

type OnColor = Rc<dyn Fn(String, &mut Window, &mut App)>;

struct Pick {
    open: bool,
    h: f32,
    s: f32,
    v: f32,
    last: Option<u32>,
    input: Entity<TextInput>,
    on_change: Option<OnColor>,
    trigger: Rc<Cell<Bounds<Pixels>>>,
    sv: Rc<Cell<Bounds<Pixels>>>,
    hue: Rc<Cell<Bounds<Pixels>>>,
    _sub: Subscription,
}

#[derive(Clone)]
struct Drag(SharedString);

struct Nothing;
impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub fn parse(hex: &str) -> Option<u32> {
    let h = hex.trim().trim_start_matches('#');
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

pub fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

fn to_hsv(c: u32) -> (f32, f32, f32) {
    let (r, g, b) = (((c >> 16) & 255) as f32 / 255., ((c >> 8) & 255) as f32 / 255., (c & 255) as f32 / 255.);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0. {
        0.
    } else if max == r {
        ((g - b) / d).rem_euclid(6.)
    } else if max == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    (h / 6., if max == 0. { 0. } else { d / max }, max)
}

fn from_hsv(h: f32, s: f32, v: f32) -> u32 {
    let f = |n: f32| {
        let k = (n + h * 6.) % 6.;
        v - v * s * k.min(4. - k).clamp(0., 1.)
    };
    let b = |x: f32| (x * 255.).round().clamp(0., 255.) as u32;
    (b(f(5.)) << 16) | (b(f(3.)) << 8) | b(f(1.))
}

impl Pick {
    /// Sets the colour from the square or hue bar: updates the hex field and reports it.
    fn set(&mut self, h: f32, s: f32, v: f32, window: &mut Window, cx: &mut Context<Self>) {
        (self.h, self.s, self.v) = (h, s, v);
        let c = from_hsv(h, s, v);
        cx.notify();
        if self.last == Some(c) { return; }
        self.last = Some(c);
        self.input.update(cx, |i, cx| i.set_text(hex(c).to_uppercase(), cx));
        if let Some(f) = self.on_change.clone() { f(hex(c), window, cx); }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }
}

fn frac(x: Pixels, lo: Pixels, len: Pixels) -> f32 {
    if len <= px(0.) { return 0.; }
    ((x - lo) / len).clamp(0., 1.)
}

/// `value` and the callback use "#rrggbb". `id` must be unique on screen.
pub fn picker(
    id: impl Into<SharedString>,
    value: &str,
    on_change: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    swatch(id, value, false, 30., on_change, window, cx)
}

/// Like `picker`, but `rainbow` shows a colour wheel on the swatch instead of the colour
/// (Settings uses it as the "pick any colour" button next to fixed swatches).
pub fn swatch(
    id: impl Into<SharedString>,
    value: &str,
    rainbow: bool,
    size: f32,
    on_change: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: SharedString = id.into();
    let p = Palette::get(cx);
    let st = window.use_keyed_state(ElementId::Name(format!("cp:{id}").into()), cx, |window, cx| {
        let input = cx.new(|cx| TextInput::new(cx, "#RRGGBB"));
        let _sub = cx.subscribe_in(&input, window, |this: &mut Pick, input, e, window, cx| match e {
            InputEvent::Changed => {
                if let Some(c) = parse(&input.read(cx).text())
                    && this.last != Some(c)
                {
                    let (h, s, v) = to_hsv(c);
                    (this.h, this.s, this.v, this.last) = (h, s, v, Some(c));
                    if let Some(f) = this.on_change.clone() { f(hex(c), window, cx); }
                    cx.notify();
                }
            }
            InputEvent::Enter | InputEvent::Escape => this.close(cx),
        });
        Pick {
            open: false, h: 0., s: 0., v: 0., last: None, input, on_change: None,
            trigger: Default::default(), sv: Default::default(), hue: Default::default(), _sub,
        }
    });
    let c = parse(value).unwrap_or(0);
    let f: OnColor = Rc::new(on_change);
    st.update(cx, |s, cx| {
        s.on_change = Some(f);
        if s.last != Some(c) {
            let (h, sa, v) = to_hsv(c);
            // Keep the hue when the colour is grey, so the square doesn't jump to red.
            if sa > 0. && v > 0. { s.h = h; }
            (s.s, s.v, s.last) = (sa, v, Some(c));
            s.input.update(cx, |i, cx| i.set_text(hex(c).to_uppercase(), cx));
        }
    });
    let (open, h, sa, v, input, trig, sv_b, hue_b) = {
        let s = st.read(cx);
        (s.open, s.h, s.s, s.v, s.input.clone(), s.trigger.clone(), s.sv.clone(), s.hue.clone())
    };
    let shown = kit::tween(format!("cp:{id}"), if open { 1. } else { 0. }, 160., window, cx);

    let trigger = div()
        .id(ElementId::Name(format!("cpt:{id}").into()))
        .relative()
        .flex_none()
        .size(u(size))
        .rounded_full()
        .cursor_pointer()
        .when(!rainbow, |d| d.bg(rgb(c)))
        .child(canvas({ let t = trig.clone(); move |b, _, _| t.set(b) }, move |b, _, window, _| {
            if !rainbow { return; }
            let n = 48;
            let center = b.center();
            let r = b.size.width / 2.;
            for i in 0..n {
                let a0 = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2 + 0.02;
                let mut pb = PathBuilder::fill();
                pb.move_to(center);
                pb.line_to(point(center.x + r * a0.cos(), center.y + r * a0.sin()));
                pb.line_to(point(center.x + r * a1.cos(), center.y + r * a1.sin()));
                pb.close();
                if let Ok(path) = pb.build() {
                    window.paint_path(path, hsla(i as f32 / n as f32, 1., 0.65, 1.));
                }
            }
        }).absolute().size_full())
        .on_click({
            let (st, input) = (st.clone(), input.clone());
            move |_, w, cx| {
                let now = !st.read(cx).open;
                st.update(cx, |s, cx| { s.open = now; cx.notify(); });
                if now { TextInput::focus(&input, w, cx); }
            }
        });

    let sv_drag: SharedString = format!("cpsv:{id}").into();
    let hue_drag: SharedString = format!("cph:{id}").into();
    let pick_sv = {
        let st = st.clone();
        move |pos: gpui::Point<Pixels>, b: Bounds<Pixels>, w: &mut Window, cx: &mut App| {
            let (s, v) = (frac(pos.x, b.left(), b.size.width), 1. - frac(pos.y, b.top(), b.size.height));
            st.update(cx, |p, cx| { let h = p.h; p.set(h, s, v, w, cx) });
        }
    };
    let pick_sv = Rc::new(pick_sv);
    let pick_hue = {
        let st = st.clone();
        Rc::new(move |pos: gpui::Point<Pixels>, b: Bounds<Pixels>, w: &mut Window, cx: &mut App| {
            let h = frac(pos.x, b.left(), b.size.width).min(0.9999);
            st.update(cx, |p, cx| { let (s, v) = (p.s, p.v); p.set(h, s, v, w, cx) });
        })
    };
    let hue_seg = |i: usize| {
        div()
            .flex_1()
            .h_full()
            .when(i == 0, |d| d.rounded_l_full())
            .when(i == 5, |d| d.rounded_r_full())
            .bg(linear_gradient(90., linear_color_stop(hsla(i as f32 / 6., 1., 0.5, 1.), 0.), linear_color_stop(hsla((i + 1) as f32 / 6., 1., 0.5, 1.), 1.)))
    };

    let popover = shown > 0.001;
    div()
        .flex_none()
        .child(trigger)
        .when(popover, |d| {
            d.child(
                deferred(
                    anchored().anchor(Anchor::TopRight).attach(trig.get(), Anchor::BottomRight).offset(point(px(0.), px(10.))).snap_to_window_with_margin(px(8.)).child(
                        div()
                            .id(ElementId::Name(format!("cpp:{id}").into()))
                            .occlude()
                            .w(u(236.))
                            .p(u(14.))
                            .flex()
                            .flex_col()
                            .gap(u(12.))
                            .rounded(u(16.))
                            .bg(p.panel)
                            .border_1()
                            .border_color(p.line)
                            .shadow(vec![shadow(0., 20., 50., 0x000000a0)])
                            .opacity(shown)
                            .mt(u(-6. * (1. - shown)))
                            .on_mouse_down_out({
                                let st = st.clone();
                                move |e, _, cx| {
                                    if !trig.get().contains(&e.position) { st.update(cx, |s, cx| s.close(cx)); }
                                }
                            })
                            .child(
                                div()
                                    .id(ElementId::Name(sv_drag.clone()))
                                    .relative()
                                    .w_full()
                                    .h(u(150.))
                                    .rounded(u(10.))
                                    .cursor_crosshair()
                                    .bg(hsla(h, 1., 0.5, 1.))
                                    .child(canvas({ let b = sv_b.clone(); move |bounds, _, _| b.set(bounds) }, |_, _, _, _| {}).absolute().size_full())
                                    .child(div().absolute().size_full().rounded(u(10.)).bg(linear_gradient(90., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(alpha(rgb(0xffffff), 0.), 1.))))
                                    .child(div().absolute().size_full().rounded(u(10.)).bg(linear_gradient(180., linear_color_stop(alpha(rgb(0), 0.), 0.), linear_color_stop(rgb(0), 1.))))
                                    .child(div().absolute().size_full().rounded(u(10.)).border_1().border_color(alpha(rgb(0x888888), 0.2)))
                                    .child(
                                        div()
                                            .absolute()
                                            .left(gpui::relative(sa))
                                            .top(gpui::relative(1. - v))
                                            .ml(u(-8.))
                                            .mt(u(-8.))
                                            .size(u(16.))
                                            .rounded_full()
                                            .border(u(3.))
                                            .border_color(rgb(0xffffff))
                                            .bg(rgb(c))
                                            .shadow(vec![shadow(0., 2., 8., 0x00000080)]),
                                    )
                                    .on_mouse_down(MouseButton::Left, { let (f, b) = (pick_sv.clone(), sv_b.clone()); move |e, w, cx| f(e.position, b.get(), w, cx) })
                                    .on_drag(Drag(sv_drag.clone()), |_, _, _, cx| cx.new(|_| Nothing))
                                    .on_drag_move::<Drag>({
                                        let (f, k) = (pick_sv.clone(), sv_drag.clone());
                                        move |e, w, cx| if e.drag(cx).0 == k { f(e.event.position, e.bounds, w, cx) }
                                    }),
                            )
                            .child(
                                div()
                                    .id(ElementId::Name(hue_drag.clone()))
                                    .relative()
                                    .w_full()
                                    .h(u(14.))
                                    .cursor_pointer()
                                    .flex()
                                    .child(canvas({ let b = hue_b.clone(); move |bounds, _, _| b.set(bounds) }, |_, _, _, _| {}).absolute().size_full())
                                    .children((0..6).map(hue_seg))
                                    .child(
                                        div()
                                            .absolute()
                                            .left(gpui::relative(h))
                                            .top(u(-2.))
                                            .ml(u(-9.))
                                            .size(u(18.))
                                            .rounded_full()
                                            .border(u(3.))
                                            .border_color(rgb(0xffffff))
                                            .bg(hsla(h, 1., 0.5, 1.))
                                            .shadow(vec![shadow(0., 2., 8., 0x00000080)]),
                                    )
                                    .on_mouse_down(MouseButton::Left, { let (f, b) = (pick_hue.clone(), hue_b.clone()); move |e, w, cx| f(e.position, b.get(), w, cx) })
                                    .on_drag(Drag(hue_drag.clone()), |_, _, _, cx| cx.new(|_| Nothing))
                                    .on_drag_move::<Drag>({
                                        let (f, k) = (pick_hue.clone(), hue_drag.clone());
                                        move |e, w, cx| if e.drag(cx).0 == k { f(e.event.position, e.bounds, w, cx) }
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(u(10.))
                                    .child(div().flex_none().size(u(40.)).rounded(u(12.)).bg(rgb(c)).border_1().border_color(p.line))
                                    .child(div().flex_1().on_mouse_down(MouseButton::Left, { let i = input.clone(); move |_, w, cx| TextInput::focus(&i, w, cx) }).child(kit::field(&input, true, window, cx))),
                            ),
                    ),
                )
                .with_priority(1),
            )
        })
        .into_any_element()
}
