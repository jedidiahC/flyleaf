//! The window's own title bar.
use crate::{
    app::{Flyleaf, Screen},
    ui::{motion::{self, along, glide, tip, within}, theme::{alpha, mix}},
};
use gpui::{AnimationExt, Context, Div, FontWeight, Rgba, Window, WindowControlArea, div, prelude::*, px};
use std::time::Instant;

/// How far the logomark brightens under the pointer. The rest is kept for being home.
const OFFERED: f32 = 0.5;

/// The icon's two leaves, then the name. `lit` goes from 0, muted, to 1, full ink.
fn logomark(ink: Rgba, lit: f32) -> Div {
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
        // An EPUB's bar is quieter than its text, but the logomark still needs somewhere brighter to go.
        let mark = if matches!(self.screen, Screen::Epub(_)) { t.ink } else { ink };
        let shelf = matches!(self.screen, Screen::Library);
        // Each book colours the bar, so changing books blends rather than blinks.
        if self.bar_now.is_some_and(|c| c != (bg, ink, mark)) && self.was_theme.is_none() && !cx.reduce_motion() {
            self.bar_was = self.bar_now.map(|c| (c, Instant::now()));
        }
        self.bar_now = Some((bg, ink, mark));
        // Going home cuts: from a dark bar to a light one, the ink would vanish into the blend halfway.
        if shelf {
            self.bar_was = None;
        }
        let (bg, ink, mark) = match self.bar_was {
            Some((was, at)) if within(at, motion::LIGHT) => {
                window.request_animation_frame();
                let k = along(at, motion::LIGHT);
                (mix(was.0, bg, k), mix(was.1, ink, k), mix(was.2, mark, k))
            }
            _ => (bg, ink, mark),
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
            // The same mark everywhere, so the tabs beside it never shift. In a book it's the way back.
            .when(!shelf, |d| {
                d.cursor_pointer()
                    .tooltip(tip("Back to the library", "Esc", t))
                    .on_click(cx.listener(|this, _, window, cx| this.to_library(window, cx)))
            })
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.home_hover = *over;
                cx.notify();
            }))
            // Full while you're home, at once. Part way when the pointer offers to take you there.
            .with_spring("home-light", glide(if shelf { 1. } else if self.home_hover { OFFERED } else { 0. }), move |d, lit| {
                d.child(logomark(mark, if shelf { 1. } else { lit }))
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
