//! Scrolling that glides. Keys and the wheel say how far; this gets there over the next few frames.
use gpui::{App, Div, ListOffset, ListState, ScrollDelta, ScrollEvent, Window, div, prelude::*, px};
use std::time::{Duration, Instant};

/// How eagerly it closes the gap, per second. A tap settles in about a quarter of a second.
const PULL: f32 = 24.;
/// The same for moves nobody asked for outright: slow enough to read as help.
const GENTLE: f32 = 11.;
/// Never more than this in one frame. Lists only know the heights of what's near the window,
/// so a bigger step could land somewhere else entirely.
const STRIDE: f32 = 400.;
/// After a hitch, carry on from where we were instead of leaping to catch up.
const LONGEST_FRAME: f32 = 1. / 30.;
/// How long the first frame counts as, so a press shows at once.
const HEAD_START: Duration = Duration::from_millis(8);

/// Speed carries over from one press to the next, so a held key is one long movement.
#[derive(Default)]
pub struct Scroller {
    /// Pixels still to go, down being positive, and pixels a second.
    left: f32,
    speed: f32,
    last: Option<Instant>,
    /// Where the list was before the last real step. Still there next frame means it hit an end.
    seen: Option<ListOffset>,
    /// Exactly where to finish, when it's a place and not a distance.
    land: Option<ListOffset>,
    /// What that place is called by whoever sent us there.
    target: Option<usize>,
    gentle: bool,
    /// The wheel asked last, not a key.
    wheeled: bool,
    /// Fingers on a trackpad asked last. They're already smooth, so gliding would only trail behind.
    fingers: bool,
}

impl Scroller {
    pub fn by(&mut self, distance: f32) {
        // Whoever takes over from a nudge goes only as far as they asked.
        if std::mem::take(&mut self.gentle) {
            self.left = 0.;
        }
        self.set_off();
        self.land = None;
        self.target = None;
        self.wheeled = false;
        if std::mem::take(&mut self.fingers) {
            self.left = 0.;
        }
        self.left += distance;
    }

    /// Follow the wheel or the trackpad. False if it's only going sideways.
    pub fn wheel(&mut self, e: &ScrollEvent) -> bool {
        let distance = wheel(e);
        if distance == 0. {
            return false;
        }
        match e.delta {
            ScrollDelta::Lines(_) => self.by_wheel(distance),
            ScrollDelta::Pixels(_) => self.by_fingers(distance),
        }
        true
    }

    pub fn by_wheel(&mut self, distance: f32) {
        self.by(distance);
        self.wheeled = true;
    }

    fn by_fingers(&mut self, distance: f32) {
        // Several can arrive between frames. A glide already under way gives in to them.
        let waiting = if self.fingers { self.left } else { 0. };
        self.stop();
        self.left = waiting + distance;
        self.fingers = true;
    }

    pub fn wheeled(&self) -> bool {
        self.wheeled
    }

    pub fn to(&mut self, target: usize, land: ListOffset, distance: f32) {
        self.set_off();
        self.gentle = false;
        self.fingers = false;
        self.target = Some(target);
        self.land = Some(land);
        self.left = distance;
    }

    /// Like `to`, but in no hurry.
    pub fn nudge(&mut self, target: usize, land: ListOffset, distance: f32) {
        self.to(target, land, distance);
        self.gentle = true;
    }

    pub fn moving(&self) -> bool {
        self.left != 0. || self.land.is_some()
    }

    pub fn nudging(&self) -> bool {
        self.gentle
    }

    fn set_off(&mut self) {
        if !self.moving() {
            self.last = Instant::now().checked_sub(HEAD_START);
        }
    }

    /// The place it's on its way to.
    pub fn target(&self) -> Option<usize> {
        self.target
    }

    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// The list was moved or measured afresh under us: keep the speed, but let it draw before stepping.
    pub fn settle(&mut self, scale: f32) {
        self.left *= scale;
        self.speed *= scale;
        self.last = None;
        self.seen = None;
    }

    /// Critically damped, so it never overshoots, and the same at any frame rate.
    fn step(&mut self, dt: f32) -> f32 {
        let was = self.left;
        let pull = if self.gentle { GENTLE } else { PULL };
        let c = pull * was - self.speed;
        let fade = (-pull * dt).exp();
        let left = (was + c * dt) * fade;
        self.speed = (self.speed + pull * c * dt) * fade;
        let moved = was - left;
        if moved.abs() > STRIDE {
            let moved = STRIDE.copysign(moved);
            self.speed = moved / dt;
            self.left = was - moved;
            return moved;
        }
        // Close enough, or carried past by speed from an earlier press.
        if left.abs() < 0.5 || (left < 0.) != (was < 0.) {
            self.left = 0.;
            return was;
        }
        self.left = left;
        moved
    }

    /// Move the list one frame along. True while there's further to go.
    pub fn tick(&mut self, list: &ListState, still: bool) -> bool {
        if !self.moving() {
            self.stop();
            return false;
        }
        let here = list.logical_scroll_top();
        let stuck = self.seen.is_some_and(|s| {
            s.item_ix == here.item_ix && (s.offset_in_item - here.offset_in_item).as_f32().abs() < 0.5
        });
        if self.fingers {
            let moved = self.left.clamp(-STRIDE, STRIDE);
            list.scroll_by(px(moved));
            self.left -= moved;
            return self.left != 0.;
        }
        if still && self.land.is_none() {
            list.scroll_by(px(self.left));
        }
        if !still && !stuck && self.left != 0. {
            let now = Instant::now();
            // No clock means the list has just been moved: this frame lets it measure what's around it.
            let dt = self.last.replace(now).map_or(0., |l| (now - l).as_secs_f32().min(LONGEST_FRAME));
            if dt == 0. {
                return true;
            }
            let moved = self.step(dt);
            list.scroll_by(px(moved));
            self.seen = (moved.abs() > 1.).then_some(here);
            if self.left != 0. {
                return true;
            }
        }
        if let Some(land) = self.land {
            list.scroll_to(land);
        }
        self.stop();
        false
    }
}

/// How far a turn of the wheel asks to go. Zero when it's sideways.
fn wheel(e: &ScrollEvent) -> f32 {
    -e.delta.pixel_delta(px(20.)).y.as_f32()
}

/// The same as zoom: a click of the wheel is a step, and a trackpad works up to one.
pub fn wheel_zoom(e: &ScrollEvent) -> f32 {
    match e.delta {
        ScrollDelta::Lines(by) if by.y == 0. => 0.,
        ScrollDelta::Lines(by) => by.y.signum(),
        ScrollDelta::Pixels(by) => by.y.as_f32() / 60.,
    }
}

/// Lies over a list, inside something `relative`, and hears the wheel before the list can jump.
/// Clicks and hovers go straight through.
pub fn wheel_layer(on: impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static) -> Div {
    div().absolute().top_0().left_0().size_full().on_scroll(on)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Scroller, dt: f32, frames: usize) -> Vec<f32> {
        (0..frames).map_while(|_| (s.left != 0.).then(|| s.step(dt))).collect()
    }

    #[test]
    fn arrives_exactly_without_turning_back() {
        for (distance, dt) in [(80., 1. / 60.), (-80., 1. / 165.), (900., 1. / 60.), (9000., 1. / 30.)] {
            let mut s = Scroller::default();
            s.by(distance);
            let steps = run(&mut s, dt, 1000);
            assert_eq!(s.left, 0.);
            assert!((steps.iter().sum::<f32>() - distance).abs() < 0.1, "{distance}");
            assert!(steps.iter().all(|m| m.signum() == distance.signum() && m.abs() <= STRIDE));
        }
    }

    #[test]
    fn a_tap_is_quick_at_any_frame_rate() {
        for fps in [60., 144., 240.] {
            let mut s = Scroller::default();
            s.by(80.);
            let took = run(&mut s, 1. / fps, 1000).len() as f32 / fps;
            assert!((0.2..0.4).contains(&took), "{took}s at {fps}");
        }
    }

    #[test]
    fn a_held_key_runs_steadily() {
        // 30 repeats a second at 60 frames: once up to speed, no frame should stutter.
        let mut s = Scroller::default();
        let mut steps = Vec::new();
        for _ in 0..60 {
            s.by(80.);
            steps.extend([s.step(1. / 60.), s.step(1. / 60.)]);
        }
        let cruising = &steps[60..];
        let (lo, hi) = cruising.iter().fold((f32::MAX, 0f32), |(l, h), m| (l.min(*m), h.max(*m)));
        assert!(hi - lo < 10., "{lo} to {hi}");
    }

    #[test]
    fn fingers_are_followed_exactly() {
        let list = ListState::new(100, gpui::ListAlignment::Top, px(500.)).with_uniform_item_height(px(50.));
        let mut s = Scroller::default();
        s.by(900.);
        s.by_fingers(30.);
        s.by_fingers(12.);
        assert!(!s.tick(&list, false) && !s.moving());
        let top = list.logical_scroll_top();
        assert_eq!(top.item_ix as f32 * 50. + top.offset_in_item.as_f32(), 42.);
        // More than a frame's worth is spread out, and a key starts afresh.
        s.by_fingers(STRIDE + 10.);
        assert!(s.tick(&list, false));
        s.by(80.);
        assert_eq!(s.left, 80.);
    }

    #[test]
    fn changing_your_mind_cancels_out() {
        let mut s = Scroller::default();
        s.by(400.);
        let mut moved = s.step(1. / 60.) + s.step(1. / 60.);
        s.by(-400.);
        moved += run(&mut s, 1. / 60., 1000).iter().sum::<f32>();
        assert!(moved.abs() < 0.1, "{moved}");
    }
}
