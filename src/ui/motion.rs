//! Small movements, all from design/tokens.md. GPUI makes them instant when the system asks for stillness.
//! Nothing here moves anything because the pointer is over it; hovering only changes light and colour.
use crate::ui::theme::Theme;
use gpui::{
    AnimationElement, AnimationExt, AnyView, App, Context, ElementId, IntoElement, Render, SharedString,
    SpringAnimation, SpringConfig, Styled, Window, div, prelude::*, px,
};
use std::time::{Duration, Instant};

/// Settles in about 160ms without overshooting.
const QUICK: SpringConfig = SpringConfig::new(900., 60., 1.);

pub const POPOVER: u64 = 140;
pub const VIEW: u64 = 200;
pub const LIGHT: u64 = 240;
pub const ART: u64 = 280;

/// Quick to start, slow to settle.
pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// How far along something that began at `since` is, eased.
pub fn along(since: Instant, ms: u64) -> f32 {
    ease(since.elapsed().as_secs_f32() * 1000. / ms as f32)
}

pub fn within(since: Instant, ms: u64) -> bool {
    since.elapsed() < Duration::from_millis(ms)
}

/// Heads for `to` whenever it changes, from wherever it had got to.
pub fn glide(to: f32) -> SpringAnimation<f32> {
    // Fine enough for fractions; positions in pixels just take a frame or two longer.
    SpringAnimation::new(QUICK).to(to).with_epsilon(0.004)
}

pub trait Arrive: IntoElement + Styled + Sized + 'static {
    /// Fade in the first time this id is drawn.
    fn arrive(self, id: impl Into<ElementId>, ms: u64) -> AnimationElement<Self> {
        let fade = gpui::Animation::new(Duration::from_millis(ms)).with_easing(ease);
        self.with_animation(id, fade, |d, p| d.opacity(p))
    }
}
impl<E: IntoElement + Styled + 'static> Arrive for E {}

/// What an icon does, and the key that does it too.
struct Tip {
    what: SharedString,
    key: SharedString,
    theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .pt(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(10.))
                    .h(px(30.))
                    .rounded(px(6.))
                    .bg(t.sel)
                    .text_color(t.sel_ink)
                    .font_family("Schibsted Grotesk")
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .shadow(t.pop_shadow())
                    .child(self.what.clone())
                    .when(!self.key.is_empty(), |d| d.child(div().opacity(0.62).child(self.key.clone()))),
            )
            .arrive("tip", POPOVER)
    }
}

pub fn tip(
    what: impl Into<SharedString>,
    key: impl Into<SharedString>,
    theme: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (what, key) = (what.into(), key.into());
    move |_, cx| cx.new(|_| Tip { what: what.clone(), key: key.clone(), theme }).into()
}
