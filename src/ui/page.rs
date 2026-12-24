//! What a quiet page is set from, on the first run and in setup: one column, a few sizes of type, two buttons.
use crate::ui::theme::Theme;
use gpui::{Div, FontWeight, Stateful, div, prelude::*, px};

pub fn leaf() -> Div {
    div().w_full().max_w(px(460.)).flex().flex_col()
}
pub fn passage(t: Theme) -> Div {
    div().font_family("Literata").text_size(px(20.)).line_height(px(33.)).text_color(t.read)
}
pub fn body(t: Theme) -> Div {
    div().text_size(px(16.)).line_height(px(25.)).text_color(t.ink2)
}
pub fn small(t: Theme) -> Div {
    div().mt(px(20.)).text_size(px(13.)).text_color(t.ink3)
}
pub fn aside(t: Theme, text: impl IntoElement) -> Div {
    div().text_color(t.ink3).child(text)
}
pub fn actions(tight: bool) -> Div {
    div().mt(px(if tight { 20. } else { 32. })).flex().items_center().gap(px(12.))
}
fn button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_4()
        .h(px(36.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(label)
}
pub fn quiet(id: &'static str, label: &'static str, t: Theme) -> Stateful<Div> {
    button(id, label).border_1().border_color(t.ink).hover(move |s| s.bg(t.hover))
}
/// The one button to press if you only press one.
pub fn primary(id: &'static str, label: &'static str, t: Theme) -> Stateful<Div> {
    button(id, label).bg(t.sel).text_color(t.sel_ink).hover(|s| s.opacity(0.88)).active(|s| s.opacity(0.72))
}
