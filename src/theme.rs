//! Colours from design/tokens.md. The chrome is neutral; books bring the colour.
use crate::palette::PALETTE;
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

    pub fn cover_shadow(&self) -> Vec<BoxShadow> {
        let (a, b) = if self.mode == Mode::Night { (0x99, 0x66) } else { (0x33, 0x1A) };
        vec![shadow(1., 2., a), shadow(5., 12., b)]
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
