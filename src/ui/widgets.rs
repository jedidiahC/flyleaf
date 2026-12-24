//! Small pieces every screen shares.
use crate::ui::{icons, theme::Theme};
use gpui::{Div, ElementId, FontWeight, Rgba, SharedString, Stateful, div, prelude::*, px};

pub fn heading(text: &'static str) -> Div {
    div().text_size(px(32.)).line_height(px(36.)).font_weight(FontWeight::BOLD).child(text)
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
