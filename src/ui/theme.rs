//! Colours from design/tokens.md. The chrome is neutral; books bring the colour.
use crate::ui::palette::PALETTE;
use gpui::{BoxShadow, Hsla, Rgba, point, px, rgb, rgba};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Day,
    Dusk,
    Night,
}

impl Mode {
    pub const ALL: [(Mode, &'static str); 3] =
        [(Mode::Day, "Day"), (Mode::Dusk, "Dusk"), (Mode::Night, "Night")];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|m| m.0 == self).unwrap().1
    }
    pub fn from_name(name: &str) -> Self {
        Self::ALL.iter().find(|m| m.1 == name).map_or(Mode::Night, |m| m.0)
    }
    pub fn next(self) -> Self {
        match self {
            Mode::Day => Mode::Dusk,
            Mode::Dusk => Mode::Night,
            Mode::Night => Mode::Day,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub mode: Mode,
    pub bg: Rgba,
    pub sunk: Rgba,
    pub hover: Rgba,
    pub line: Rgba,
    pub ink: Rgba,
    pub ink2: Rgba,
    pub ink3: Rgba,
    pub sel: Rgba,
    pub sel_ink: Rgba,
    pub read: Rgba,
    pub desk: Rgba,
    pub desk2: Rgba,
    pub desk_ink: Rgba,
    pub desk_line: Rgba,
}

impl Theme {
    pub fn of(mode: Mode) -> Self {
        let c: [u32; 14] = match mode {
            Mode::Day => [
                0xFFFFFF, 0xF3F3F2, 0xE9E9E7, 0xDEDEDB, 0x161616, 0x565654, 0x6A6A68, 0x161616, 0xFFFFFF,
                0x1B1B1B, 0x2A2A2C, 0x202022, 0xEDEDEB, 0x3D3D40,
            ],
            Mode::Dusk => [
                0xF6E1D4, 0xEFD5C5, 0xE6C7B4, 0xDDBCA8, 0x2E1C17, 0x63463B, 0x6F5044, 0x2E1C17, 0xFBECE2,
                0x33211B, 0x33241F, 0x281B17, 0xF6E1D4, 0x4C3730,
            ],
            Mode::Night => [
                0x141416, 0x0D0D0F, 0x29292D, 0x303034, 0xECEBE9, 0xB1B0AE, 0x92918F, 0xECEBE9, 0x141416,
                0xCFCDC9, 0x0D0D0F, 0x141416, 0xECEBE9, 0x303034,
            ],
        };
        let c = c.map(rgb);
        Theme {
            mode, bg: c[0], sunk: c[1], hover: c[2], line: c[3], ink: c[4], ink2: c[5], ink3: c[6],
            sel: c[7], sel_ink: c[8], read: c[9], desk: c[10], desk2: c[11], desk_ink: c[12],
            desk_line: c[13],
        }
    }

    /// Part way from one theme to another. The mode is already the new one.
    pub fn between(from: &Theme, to: &Theme, k: f32) -> Theme {
        let m = |f: fn(&Theme) -> Rgba| mix(f(from), f(to), k);
        Theme {
            mode: to.mode,
            bg: m(|t| t.bg),
            sunk: m(|t| t.sunk),
            hover: m(|t| t.hover),
            line: m(|t| t.line),
            ink: m(|t| t.ink),
            ink2: m(|t| t.ink2),
            ink3: m(|t| t.ink3),
            sel: m(|t| t.sel),
            sel_ink: m(|t| t.sel_ink),
            read: m(|t| t.read),
            desk: m(|t| t.desk),
            desk2: m(|t| t.desk2),
            desk_ink: m(|t| t.desk_ink),
            desk_line: m(|t| t.desk_line),
        }
    }

    pub fn cover_shadow(&self) -> Vec<BoxShadow> {
        self.cover_lift(0.)
    }
    /// A cover's shadow deepens under the pointer; `k` goes from 0 at rest to 1.
    pub fn cover_lift(&self, k: f32) -> Vec<BoxShadow> {
        let night = self.mode == Mode::Night;
        let (a, b) = if night { ((0x99, 0x99), (0x66, 0x8C)) } else { ((0x33, 0x38), (0x1A, 0x2E)) };
        let at = |from: f32, to: f32| from + (to - from) * k;
        let tone = |(from, to): (u32, u32)| at(from as f32, to as f32).round().clamp(0., 255.) as u32;
        vec![shadow(at(1., 2.), at(2., 4.), tone(a)), shadow(at(5., 14.), at(12., 28.), tone(b))]
    }
    pub fn page_shadow(&self) -> Vec<BoxShadow> {
        vec![shadow(2., 6., 0x59), shadow(12., 36., 0x47)]
    }
    pub fn pop_shadow(&self) -> Vec<BoxShadow> {
        let (a, b) = if self.mode == Mode::Night { (0x80, 0x99) } else { (0x1A, 0x2E) };
        vec![shadow(2., 6., a), shadow(16., 44., b)]
    }
}

fn shadow(y: f32, blur: f32, alpha: u32) -> BoxShadow {
    BoxShadow {
        color: Hsla::from(rgba(alpha)),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

/// The colours one book brings with it.
#[derive(Clone, Copy)]
pub struct Tint {
    pub ground: Rgba,
    pub ink: Rgba,
    pub shapes: [Rgba; 3],
}

impl Tint {
    /// Covers keep their day colours in every theme.
    pub fn cover(letter: usize) -> Self {
        let p = PALETTE[letter].map(rgb);
        Tint { ground: p[0], ink: p[4], shapes: [p[1], p[2], p[3]] }
    }
    pub fn between(from: Tint, to: Tint, k: f32) -> Self {
        let m = |a, b| mix(a, b, k);
        Tint {
            ground: m(from.ground, to.ground),
            ink: m(from.ink, to.ink),
            shapes: [0, 1, 2].map(|i| m(from.shapes[i], to.shapes[i])),
        }
    }
    /// Large areas sink towards the night ground after dark.
    pub fn field(letter: usize, mode: Mode) -> Self {
        if mode != Mode::Night {
            return Self::cover(letter);
        }
        let p = PALETTE[letter].map(rgb);
        let night = rgb(0x141416);
        Tint {
            ground: p[5],
            ink: p[6],
            shapes: [mix(p[1], night, 0.35), mix(p[2], night, 0.45), mix(p[3], night, 0.45)],
        }
    }
}

pub fn bar(letter: usize, mode: Mode) -> Rgba {
    rgb(PALETTE[letter][if mode == Mode::Night { 2 } else { 0 }])
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let m = |a: f32, b: f32| a * (1. - t) + b * t;
    Rgba { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: 1. }
}

pub fn alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a, ..c }
}
