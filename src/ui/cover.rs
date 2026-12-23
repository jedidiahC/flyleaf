//! Generated covers: a ground, a title and a motif of rounded rectangles, all decided by the title.
use crate::{
    books::library::{Book, Format},
    ui::theme::{Tint, alpha},
};
use gpui::{
    Div, FontWeight, ObjectFit, RenderImage, Rgba, SharedString, black, div, img, prelude::*, px,
};
use std::sync::Arc;

/// Mulberry32 and FNV-1a, so covers match the prototype exactly.
pub struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64 / 4_294_967_296.0) as f32
    }
    pub fn pick(&mut self, n: usize) -> usize {
        (self.next() * n as f32) as usize
    }
}

pub fn hash(s: &str) -> u32 {
    s.chars().fold(2_166_136_261, |h, c| (h ^ c as u32).wrapping_mul(16_777_619))
}

/// `w` wide, 3/4 `w` tall. Corner radii are in units of `w`: tl, tr, br, bl.
pub fn motif(seed: &str, tint: Tint, w: f32) -> Div {
    let h = w * 0.75;
    let mut root = div().relative().w(px(w)).h(px(h)).overflow_hidden();
    let shape = |x: f32, y: f32, sw: f32, sh: f32, color: Rgba, r: [f32; 4]| {
        div()
            .absolute()
            .left(px(x / 100. * w))
            .top(px(y / 100. * h))
            .w(px(sw / 100. * w))
            .h(px(sh / 100. * h))
            .bg(color)
            .rounded_tl(px(r[0] * w))
            .rounded_tr(px(r[1] * w))
            .rounded_br(px(r[2] * w))
            .rounded_bl(px(r[3] * w))
    };
    // GPUI caps a radius at half the side, so a quarter circle is a whole one seen through a square.
    let quarter = |x: f32, y: f32, side: f32, color: Rgba, corner: usize| {
        let d = side / 100. * w;
        div()
            .absolute()
            .left(px(x / 100. * w))
            .top(px(y / 100. * h))
            .size(px(d))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .left(px(if matches!(corner, 1 | 2) { -d } else { 0. }))
                    .top(px(if matches!(corner, 2 | 3) { -d } else { 0. }))
                    .size(px(d * 2.))
                    .rounded(px(d))
                    .bg(color),
            )
    };
    let round = |side: f32| [side / 200.; 4];
    let s = hash(seed);
    let mut rng = Rng(s.wrapping_add(9));
    let c = tint.shapes;
    let mut out: Vec<Div> = Vec::new();
    match s % 8 {
        0 | 1 | 7 => {
            let mut rng = Rng(s);
            let (cw, ch) = (25., 100. / 3.);
            for y in 0..3 {
                for x in 0..4 {
                    let k = rng.next();
                    let color = c[rng.pick(3)];
                    let (px_, py) = (x as f32 * cw, y as f32 * ch);
                    if k < 0.5 {
                        let q = rng.pick(4);
                        out.push(quarter(px_, py, cw + 0.15, color, q));
                    } else if k < 0.64 {
                        out.push(shape(px_, py, cw, ch, color, round(cw)));
                    } else if k < 0.78 {
                        let r = cw / 100.;
                        let r = if rng.next() < 0.5 { [r, 0., r, 0.] } else { [0., r, 0., r] };
                        out.push(shape(px_, py, cw + 0.15, ch + 0.15, color, r));
                    } else if k < 0.88 {
                        out.push(shape(px_, py, cw + 0.15, ch + 0.15, color, [0.; 4]));
                    }
                }
            }
        }
        2 => {
            let (a, b) = (rng.pick(4), rng.pick(4));
            out.push(quarter(0., 33.4, 50., c[0], a));
            out.push(quarter(50., 33.4, 50., c[1], b));
            let x = if rng.next() < 0.5 { 12.5 } else { 62.5 };
            out.push(shape(x, 50., 25., 33.3, c[2], round(25.)));
        }
        3 => {
            let left = rng.next() < 0.5;
            for (n, color) in [75., 57., 39., 21.].into_iter().zip([c[0], c[1], c[2], tint.ground]) {
                let x = if left { 0. } else { 100. - n };
                let corner = if left { 1 } else { 0 };
                out.push(quarter(x, 100. - n * 4. / 3., n, color, corner));
            }
        }
        4 => {
            let rising = rng.next() < 0.5;
            for i in 0..7usize {
                let k = if rising { i } else { 6 - i };
                let h = 18. + k as f32 * 13.;
                let color = c[[0, 0, 1, 0, 2, 0, 1][(i + s as usize) % 7]];
                out.push(shape(i as f32 * 100. / 7., 100. - h, 100. / 7. + 0.2, h, color, [0.; 4]));
            }
        }
        5 => {
            out.push(shape(14., 40., 72., 96., c[0], round(72.)));
            out.push(shape(26., 56., 48., 64., c[1], round(48.)));
            out.push(shape(38., 72., 24., 32., c[2], round(24.)));
        }
        _ => {
            out.push(shape(0., 66.7, 100., 33.3, c[0], [0.; 4]));
            let x = 8. + rng.next() * 40.;
            out.push(shape(x, 10., 42.5, 56.7, c[1], [0.2125, 0.2125, 0., 0.]));
            out.push(shape(0., 78., 100., 2.4, tint.ground, [0.; 4]));
            out.push(shape(0., 89., 100., 2.4, tint.ground, [0.; 4]));
        }
    }
    root = root.children(out);
    root
}

fn title_size(title: &str, w: f32, serif: bool) -> f32 {
    let n = title.chars().count();
    let longest = title.split([' ', '-']).map(|s| s.chars().count()).max().unwrap_or(1).max(1);
    let k = match n {
        0..=12 => 0.165,
        13..=24 => 0.132,
        25..=42 => 0.108,
        43..=80 => 0.088,
        _ => 0.072,
    };
    (k * w).min(0.84 * w / (longest as f32 * if serif { 0.6 } else { 0.585 })).max(0.06 * w)
}

/// The book as an object: its real cover when we have one, otherwise a drawn one.
pub fn cover(book: &Book, w: f32, real: Option<Arc<RenderImage>>) -> Div {
    let tint = Tint::cover(book.letter());
    let base = div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(w * 1.5))
        .rounded(px(2.))
        .overflow_hidden()
        .bg(tint.ground)
        .text_color(tint.ink);
    let hinge = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(0.035 * w))
        .w(px(1.))
        .bg(alpha(black().into(), 0.16));

    let aspect = real.as_ref().map(|r| {
        let s = r.size(0);
        s.width.0 as f32 / s.height.0.max(1) as f32
    });
    if let (Some(real), Some(a)) = (&real, aspect.filter(|a| *a < 0.95)) {
        // Real covers keep their own proportions and stand on the shelf line, uncropped.
        let h = (w / a).min(w * 1.5);
        return base
            .h(px(h))
            .w(px(h * a))
            .child(img(real.clone()).size_full().object_fit(ObjectFit::Cover).rounded(px(2.)))
            .child(hinge);
    }

    let serif = book.format == Format::Epub;
    let size = title_size(&book.title, w, serif);
    // Slides and square scans would be butchered by a 2:3 crop, so they sit where the motif goes.
    let art = match (real, aspect) {
        (Some(real), Some(a)) => {
            div().w(px(w)).h(px(w / a)).child(img(real).size_full().object_fit(ObjectFit::Cover))
        }
        _ => motif(&book.title, tint, w),
    };
    base.child(div().absolute().left_0().bottom_0().child(art))
        .child(
            div()
                .absolute()
                .left(px(0.08 * w))
                .right(px(0.08 * w))
                .top(px(0.075 * w))
                .font_family(if serif { "Literata" } else { "Schibsted Grotesk" })
                .font_weight(if serif { FontWeight::SEMIBOLD } else { FontWeight::BOLD })
                .text_size(px(size))
                .line_height(px(size * 1.08))
                // Lines this tight cut the tails off a last g or y.
                .pb(px(size * 0.2))
                .line_clamp(((0.64 * w / (size * 1.08)) as usize).max(1))
                .text_ellipsis()
                .child(SharedString::from(book.title.clone())),
        )
        .child(hinge)
}
