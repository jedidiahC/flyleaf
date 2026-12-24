//! Bitmap work that belongs off the UI thread.
use crate::books::pdf::Bitmap;
use gpui::RenderImage;
use image::{DynamicImage, Frame, RgbaImage};
use smallvec::smallvec;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paper {
    White,
    Dim,
    Dark,
}

pub fn to_render(bitmap: Bitmap) -> Option<Arc<RenderImage>> {
    // `RgbaImage` is only a container here; the bytes are already BGRA.
    let buf = RgbaImage::from_raw(bitmap.width, bitmap.height, bitmap.bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(buf)])))
}

pub fn from_image(image: DynamicImage) -> Bitmap {
    let mut rgba = image.into_rgba8();
    rgba.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Bitmap { width: rgba.width(), height: rgba.height(), bgra: rgba.into_raw() }
}

/// Recolour a page for the room it's in. Pictures keep their colour on dark paper.
pub fn apply_paper(bitmap: &mut Bitmap, paper: Paper) {
    match paper {
        Paper::White => {}
        Paper::Dim => {
            for p in bitmap.bgra.as_chunks_mut::<4>().0 {
                for (v, tone) in p.iter_mut().zip([0xD1u32, 0xD7, 0xDA]) {
                    *v = (*v as u32 * tone / 255) as u8;
                }
            }
        }
        Paper::Dark => {
            const WHITE: [f32; 3] = [0x20 as f32, 0x1D as f32, 0x1D as f32];
            const BLACK: [f32; 3] = [0xCC as f32, 0xD0 as f32, 0xD2 as f32];
            for p in bitmap.bgra.as_chunks_mut::<4>().0 {
                let (b, g, r) = (p[0] as f32, p[1] as f32, p[2] as f32);
                let lum = (0.114 * b + 0.587 * g + 0.299 * r) / 255.;
                let spread = b.max(g).max(r) - b.min(g).min(r);
                let keep = ((spread - 24.) / 64.).clamp(0., 1.);
                for i in 0..3 {
                    let mapped = BLACK[i] + (WHITE[i] - BLACK[i]) * lum;
                    p[i] = (mapped + (p[i] as f32 - mapped) * keep) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_paper_flips_ink_and_spares_colour() {
        let mut b = Bitmap { width: 3, height: 1, bgra: vec![255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 255, 255] };
        apply_paper(&mut b, Paper::Dark);
        assert_eq!(&b.bgra[..3], &[0x20, 0x1D, 0x1D]);
        assert_eq!(&b.bgra[4..7], &[0xCC, 0xD0, 0xD2]);
        assert_eq!(&b.bgra[8..11], &[0, 0, 255]);
    }
}
