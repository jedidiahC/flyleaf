//! The patterned page inside the cover. Each tile stands for a few books and takes the colour of one,
//! so it fills up as a library is read, then settles into A to Z.
use crate::ui::{cover::{Rng, hash}, motion::ease, theme::{Theme, Tint, mix}};
use gpui::{Bounds, PathBuilder, Pixels, Point, Rgba, Window, fill, point, px, size};

const COLS: usize = 8;
/// Seconds a tile takes to change colour.
const FADE: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Shape {
    /// A quarter circle, centred on this corner: top left, then clockwise.
    Quarter(usize),
    Dot,
    /// Pointed at two opposite corners; true for bottom left to top right.
    Leaf(bool),
    Full,
    Bare,
}

/// What the endpaper knows. Times are in seconds, on whatever clock the caller keeps.
#[derive(Clone, Default)]
pub struct Endpaper {
    /// When each tile was lit and in which letter's colour, in lighting order.
    pub lit: Vec<(f32, usize)>,
    /// When it started sorting itself, and every book's letter in shelf order.
    pub sorted: Option<(f32, Vec<usize>)>,
    /// When each tile went blank again, in the order they were lit.
    pub cleared: Vec<f32>,
}

pub fn tile_count(width: f32, height: f32) -> usize {
    COLS * (height / (width / COLS as f32)).ceil().max(1.) as usize
}

fn pattern(n: usize) -> Vec<(Shape, usize)> {
    let mut rng = Rng(hash("flyleaf"));
    (0..n)
        .map(|_| {
            let k = rng.next();
            let shape = match k {
                _ if k < 0.52 => Shape::Quarter(rng.pick(4)),
                _ if k < 0.66 => Shape::Dot,
                _ if k < 0.86 => Shape::Leaf(rng.next() < 0.5),
                _ if k < 0.95 => Shape::Full,
                _ => Shape::Bare,
            };
            (shape, rng.pick(3))
        })
        .collect()
}

/// `order[k]` is the tile lit k-th: scattered, but the same every time.
fn order(n: usize) -> Vec<usize> {
    let mut rng = Rng(7);
    let mut order: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        order.swap(i, rng.pick(i + 1));
    }
    order
}

impl Endpaper {
    /// Light tiles up to `want`, taking colours from `letters`, the books seen so far.
    pub fn light(&mut self, want: usize, now: f32, letters: impl Fn(usize) -> usize) {
        while self.lit.len() < want {
            self.lit.push((now, letters(self.lit.len())));
        }
    }

    /// Blank tiles again, up to `want` of them. Only uninstalling does.
    #[cfg(windows)]
    pub fn clear(&mut self, want: usize, now: f32) {
        while self.cleared.len() < want {
            self.cleared.push(now);
        }
    }

    /// Still changing colour at `now`.
    pub fn moving(&self, now: f32) -> bool {
        self.lit.last().is_some_and(|l| now < l.0 + FADE)
            || self.cleared.last().is_some_and(|from| now < from + FADE)
            // The last tile waits for the rows before it.
            || self.sorted.as_ref().is_some_and(|s| now < s.0 + 2.)
    }

    pub fn paint(&self, b: Bounds<Pixels>, now: f32, still: bool, t: Theme, window: &mut Window) {
        let (w, h) = (b.size.width.as_f32(), b.size.height.as_f32());
        let side = w / COLS as f32;
        let scale = window.scale_factor();
        let n = tile_count(w, h);
        let mut lit = vec![None; n];
        for (&at, l) in order(n).iter().zip(&self.lit) {
            lit[at] = Some(*l);
        }
        let mut cleared = vec![None; n];
        for (&at, from) in order(n).iter().zip(&self.cleared) {
            cleared[at] = Some(*from);
        }
        let how_far = |from: f32| if still { 1. } else { ease((now - from) / FADE) };
        for (i, (shape, tone)) in pattern(n).into_iter().enumerate() {
            let (col, row) = (i % COLS, i / COLS);
            let mut now_colours = (t.sunk, t.hover);
            let mut blend = |letter: usize, k: f32| {
                let c = Tint::cover(letter);
                now_colours = (mix(now_colours.0, c.ground, k), mix(now_colours.1, c.shapes[tone], k));
            };
            if let Some((from, letter)) = lit[i] {
                blend(letter, how_far(from));
            }
            if let Some((from, letters)) = &self.sorted
                && !letters.is_empty()
            {
                let wait = row as f32 * 0.045 + col as f32 * 0.018;
                blend(letters[i * letters.len() / n], how_far(from + wait));
            }
            if let Some(from) = cleared[i] {
                let k = how_far(from);
                now_colours = (mix(now_colours.0, t.sunk, k), mix(now_colours.1, t.hover, k));
            }
            // On whole screen pixels, so neighbours neither gap nor overlap.
            let snap = |n: usize| (n as f32 * side * scale).round() / scale;
            let (x, y) = (snap(col), snap(row));
            let at = b.origin + point(px(x), px(y));
            let tile = Bounds::new(at, size(px(snap(col + 1) - x), px(snap(row + 1) - y)));
            window.paint_quad(fill(tile, now_colours.0));
            draw(shape, tile, now_colours.1, window);
        }
    }
}

fn draw(shape: Shape, tile: Bounds<Pixels>, color: Rgba, window: &mut Window) {
    // How far a Bezier's handles reach to pass for a quarter circle.
    const K: f32 = 0.5523;
    let side = tile.size.width.as_f32();
    let p = |x: f32, y: f32| -> Point<Pixels> { tile.origin + point(tile.size.width * x, tile.size.height * y) };
    let mut path = PathBuilder::fill();
    match shape {
        Shape::Bare => return,
        Shape::Full => return window.paint_quad(fill(tile, color)),
        Shape::Dot => {
            let dot = Bounds::new(p(0.14, 0.14), size(px(side * 0.72), px(side * 0.72)));
            return window.paint_quad(fill(dot, color).corner_radii(px(side * 0.36)));
        }
        Shape::Quarter(corner) => {
            // Drawn for the top left, then mirrored into place.
            let (fx, fy) = (matches!(corner, 1 | 2), matches!(corner, 2 | 3));
            let q = |x: f32, y: f32| p(if fx { 1. - x } else { x }, if fy { 1. - y } else { y });
            path.move_to(q(0., 0.));
            path.line_to(q(1., 0.));
            path.cubic_bezier_to(q(0., 1.), q(1., K), q(K, 1.));
        }
        Shape::Leaf(rising) => {
            let q = |x: f32, y: f32| p(if rising { x } else { 1. - x }, y);
            path.move_to(q(0., 1.));
            path.cubic_bezier_to(q(1., 0.), q(0., 1. - K), q(1. - K, 0.));
            path.cubic_bezier_to(q(0., 1.), q(1., K), q(K, 1.));
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_gets_its_turn_once() {
        for n in [8, 64, 120] {
            let mut all = order(n);
            all.sort();
            assert!(all.into_iter().eq(0..n));
            // A taller window only adds rows; the ones you can see stay put.
            assert_eq!(pattern(n)[..], pattern(n + 8)[..n]);
        }
    }
}
