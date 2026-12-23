//! The window's own title bar.
use crate::{
    app::{Flyleaf, Screen},
    ui::{motion::{self, along, tip, within}, theme::mix},
};
use gpui::{Context, Div, FontWeight, Rgba, Window, WindowControlArea, div, prelude::*, px};
use std::time::Instant;

impl Flyleaf {
    pub fn title_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let (bg, ink) = match &self.screen {
            Screen::Library | Screen::Asleep => (t.sunk, t.ink),
            Screen::Pdf(_) => (t.desk2, t.desk_ink),
            Screen::Epub(_) => (t.bg, t.ink2),
            Screen::Fetching(_) | Screen::Failed(_) => {
                let tint = self.field(self.letter());
                (tint.ground, tint.ink)
            }
        };
        // Each book colours the bar, so changing books blends rather than blinks.
        if self.bar_now.is_some_and(|c| c != (bg, ink)) && self.was_theme.is_none() && !cx.reduce_motion() {
            self.bar_was = self.bar_now.map(|c| (c, Instant::now()));
        }
        self.bar_now = Some((bg, ink));
        let (bg, ink) = match self.bar_was {
            Some((was, at)) if within(at, motion::LIGHT) => {
                window.request_animation_frame();
                let k = along(at, motion::LIGHT);
                (mix(was.0, bg, k), mix(was.1, ink, k))
            }
            _ => (bg, ink),
        };
        let hover = Rgba { a: 0.12, ..ink };
        let button = |id: &'static str, icon: &'static str, area: WindowControlArea, hover: Rgba| {
            div()
                .id(id)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.))
                .font_family("Segoe Fluent Icons")
                .occlude()
                .window_control_area(area)
                .hover(move |s| s.bg(hover))
                .child(icon)
        };
        let shelf = matches!(self.screen, Screen::Library);
        let home = div()
            .id("home")
            .flex_none()
            .h(px(32.))
            .ml(px(6.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .occlude()
            .text_size(px(15.))
            .font_weight(FontWeight::BOLD)
            .child("flyleaf")
            // The same word everywhere, so the tabs beside it never shift. In a book it's the way back.
            .when(!shelf, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(Rgba { a: 0.2, ..hover }))
                    .tooltip(tip("Back to the library", "Esc", t))
                    .on_click(cx.listener(|this, _, window, cx| this.to_library(window, cx)))
            });
        let tabs = self.tab_strip(ink, cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(40.))
            .w_full()
            .bg(bg)
            .text_color(ink)
            .child(home)
            .when(shelf && self.welcome.is_none() && self.tabs.is_empty() && !self.state.name.is_empty(), |d| {
                d.child(div().max_w(px(420.)).truncate().text_color(t.ink2).child(format!("{}\u{2019}s library", self.state.name)))
            })
            .child(tabs)
            .child(div().flex_1().min_w(px(48.)).h_full().window_control_area(WindowControlArea::Drag))
            .child(button("min", "\u{E921}", WindowControlArea::Min, hover))
            .child(button(
                "max",
                if window.is_maximized() { "\u{E923}" } else { "\u{E922}" },
                WindowControlArea::Max,
                hover,
            ))
            .child(button("close", "\u{E8BB}", WindowControlArea::Close, gpui::rgb(0xC42B1C)))
    }
}
