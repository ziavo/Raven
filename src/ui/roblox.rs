//! Roblox: FastFlags and the NVIDIA driver settings.

use super::kit::{self, ctl, panel, rows, toggle, Btn, Flash};
use super::theme::{alpha, u, Palette};
use super::{Hit, Section, Store};
use crate::backend::cmd;
use gpui::{div, prelude::*, AnyElement, App, Context, Div, SharedString, Window};
use serde_json::{json, Value};

struct Page;

/// Muted footnote at the bottom of a panel's rows.
pub fn foot(text: impl Into<SharedString>, warn: bool, cx: &App) -> Div {
    let p = Palette::get(cx);
    div().pt(u(12.)).px(u(20.)).pb(u(16.)).text_size(u(12.5)).text_color(if warn { p.warn } else { p.dim }).child(text.into())
}

/// `kit::row` with any element as the sub line (warnings, monospace paths).
fn row(id: &str, label: &str, sub: AnyElement, dim: bool, window: &mut Window, cx: &mut App) -> Div {
    let p = Palette::get(cx);
    let fl = match &cx.global::<Flash>().0 {
        Some((fid, at)) if fid.as_ref() == id => {
            let t = at.elapsed().as_secs_f32() / 1.4;
            if t < 1.0 { window.request_animation_frame(); }
            if t < 0.4 { 1.0 } else { (1.0 - kit::ease((t - 0.4) / 0.6)).max(0.) }
        }
        _ => 0.0,
    };
    div()
        .flex()
        .items_center()
        .gap(u(24.))
        .min_h(u(62.))
        .px(u(18.))
        .py(u(10.))
        .border_b_1()
        .border_color(p.line)
        .when(fl > 0.0, |d| d.bg(alpha(p.acc, 0.18 * fl)))
        .child(
            div()
                .flex_1()
                .min_w(u(150.))
                .flex()
                .flex_col()
                .gap(u(2.))
                .child(div().text_size(u(14.5)).text_color(if dim { p.mute } else { p.text }).child(label.to_string()))
                .child(div().text_size(u(12.5)).text_color(if dim { p.mute } else { p.dim }).child(sub)),
        )
}

fn flags(s: &Value, window: &mut Window, cx: &mut App) -> Div {
    let list = s["flags"].as_array().cloned().unwrap_or_default();
    let mut r = rows(cx);
    for f in &list {
        let id = f["id"].as_str().unwrap_or("").to_string();
        let on = f["on"] == true;
        let fid = id.clone();
        let t = toggle(format!("f-{id}"), on, false, move |on, _, _| cmd(json!({"cmd": "flag", "id": fid, "on": on})), window, cx);
        r = r.child(
            kit::row(format!("f-{id}"), f["name"].as_str().unwrap_or("").to_string(), f["desc"].as_str().map(|d| d.to_string().into()), false, false, window, cx)
                .child(ctl(false).child(t)),
        );
    }
    panel("rb-flags", "Roblox FastFlags", Some("flag"), None, window, cx).child(
        r.child(foot("Only Roblox-allowlisted flags. Written to Bloxstrap/Corestrap's config. Restart Roblox to apply.", false, cx)),
    )
}

fn smooth(s: &Value, window: &mut Window, cx: &mut App) -> Div {
    let p = Palette::get(cx);
    let (m, l) = (&s["smooth"], &s["latency"]);
    let vulkan = s["flags"].as_array().and_then(|a| a.iter().find(|f| f["id"] == "vulkan")).is_some_and(|f| f["on"] == true);
    let (m_on, m_cap, m_err) = (m["on"] == true, m["capable"] == true, m["error"] == true);
    let (l_on, l_cap) = (l["on"] == true, l["capable"] == true);
    let note = m["note"].as_str().unwrap_or("").to_string();
    let text = |t: String, warn: bool| div().when(warn, |d| d.text_color(p.warn)).child(t).into_any_element();

    let sm_sub = if m_on && !vulkan && !m_err {
        text("Only works with the Vulkan renderer. Turn it on in FastFlags.".into(), true)
    } else {
        text(note.clone(), m_err)
    };
    let ull_sub = if !l_cap {
        text("Needs an NVIDIA GPU.".into(), false)
    } else if m_err {
        text(note, true)
    } else if l_on && vulkan {
        text("Only works on DirectX 11. Turn off Vulkan in FastFlags to use it.".into(), true)
    } else {
        text("Less input lag. Roblox only, DirectX 11 only. Restart Roblox to apply.".into(), false)
    };
    let sm_t = toggle("sm-on", m_on, !m_cap, |on, _, _| cmd(json!({"cmd": "smooth", "on": on})), window, cx);
    let ull_t = toggle("sm-ull", l_on, !l_cap, |on, _, _| cmd(json!({"cmd": "latency", "on": on})), window, cx);
    let mut r = rows(cx)
        .child(row("sm-on", "Smooth Motion", sm_sub, !m_cap, window, cx).child(ctl(!m_cap).child(sm_t)))
        .child(row("sm-ull", "Ultra Low Latency", ull_sub, !l_cap, window, cx).child(ctl(!l_cap).child(ull_t)));
    if m_cap || l_cap {
        let exe = div()
            .font_family("Cascadia Mono")
            .text_size(u(11.5))
            // Zero-width spaces let the path wrap anywhere, like CSS `word-break: break-all`.
            .child(m["exe"].as_str().unwrap_or("").replace('\\', "\\\u{200b}"))
            .into_any_element();
        r = r.child(
            row("sm-exe", "Roblox version", exe, false, window, cx)
                .child(ctl(false).child(kit::button("sm-refresh", "Find latest Roblox", Btn::Plain, None, |_, _, _| cmd(json!({"cmd": "smoothrefresh"})), cx))),
        );
    }
    panel("rb-smooth", "NVIDIA", Some("bolt"), None, window, cx)
        .child(r.child(foot("Raven re-applies these automatically when Roblox updates. Each change asks for admin once.", false, cx)))
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = Store::get(cx).clone();
        match super::item(cx).as_str() {
            "smooth" => smooth(&s, window, cx),
            _ => flags(&s, window, cx),
        }
    }
}

pub fn init(_: &mut Window, cx: &mut App) -> Section {
    Section { page: cx.new(|_| Page).into(), aside: None, list: None }
}

pub fn hits(s: &Value, out: &mut Vec<Hit>) {
    for f in s["flags"].as_array().into_iter().flatten() {
        out.push(Hit {
            label: f["name"].as_str().unwrap_or("").to_string(),
            path: "Roblox › FastFlags".into(),
            item: "flags",
            target: Some(format!("f-{}", f["id"].as_str().unwrap_or(""))),
            run: None,
        });
    }
    for (label, target) in [("Smooth Motion", "sm-on"), ("Ultra Low Latency", "sm-ull")] {
        out.push(Hit { label: label.into(), path: "Roblox › NVIDIA".into(), item: "smooth", target: Some(target.into()), run: None });
    }
}
