//! Small pieces every screen shares.
use crate::ui::{icons, theme::{Theme, alpha}};
use gpui::{Div, ElementId, FontWeight, Rgba, SharedString, Stateful, div, prelude::*, px};

pub fn heading(text: &'static str) -> Div {
    div().text_size(px(32.)).line_height(px(36.)).font_weight(FontWeight::BOLD).child(text)
}

/// The icon's two leaves, then the name. `lit` goes from 0, muted, to 1, full ink.
pub fn logomark(ink: Rgba, lit: f32) -> Div {
    let lit = lit.clamp(0., 1.);
    let tone = |rest: f32, full: f32| alpha(ink, rest + (full - rest) * lit);
    // Same corners as assets/icon/flyleaf-16.svg.
    let leaf = || div().w(px(14.)).h(px(8.));
    div()
        .flex()
        .items_center()
        .gap(px(7.))
        .child(
            div()
                .flex_none()
                .child(leaf().rounded_tl(px(3.)).rounded_br(px(8.)).bg(tone(0.32, 0.55)))
                .child(leaf().rounded_bl(px(3.)).rounded_tr(px(8.)).bg(tone(0.6, 1.))),
        )
        .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).text_color(tone(0.6, 1.)).child("flyleaf"))
}

pub fn icon_button(id: impl Into<ElementId>, icon: impl Into<SharedString>, ink: Rgba, hover: Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .text_color(ink)
        .text_size(px(14.))
        .font_family(icons::FONT)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(|s| s.opacity(0.6))
        .child(icon.into())
}

pub fn switch(on: bool, t: Theme) -> Div {
    div()
        .flex_none()
        .w(px(40.))
        .h(px(22.))
        .p(px(3.))
        .flex()
        .rounded_full()
        .bg(if on { t.sel } else { t.line })
        .when(on, |d| d.justify_end())
        .child(div().size(px(16.)).rounded_full().bg(if on { t.sel_ink } else { t.ink3 }))
}

/// Something laid over the page.
pub fn sheet(t: Theme, w: f32) -> Div {
    div()
        .absolute()
        .w(px(w))
        .occlude()
        .rounded(px(10.))
        .bg(t.sunk)
        .text_color(t.ink)
        .border_1()
        .border_color(t.line)
        .shadow(t.pop_shadow())
}

pub fn commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn count(n: usize) -> String {
    format!("{} {}", commas(n), if n == 1 { "book" } else { "books" })
}
