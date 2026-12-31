//! A captured screen, and the smaller copy that the model sees.

use anyhow::{Context, Result};
use fast_image_resize::{PixelType, ResizeOptions, Resizer, images::{Image, ImageRef}};

use crate::Rect;

/// Four bytes per pixel in the order blue, green, red, unused.
#[derive(Clone)]
pub struct Frame { pub w: u32, pub h: u32, pub data: Vec<u8> }

impl Frame {
    /// What of this rectangle is on the screen, at least one pixel.
    pub fn crop(&self, r: Rect) -> Frame {
        let part = |from: i32, long: i32, all: u32| { let a = from.clamp(0, all as i32 - 1); (a as u32, (from.saturating_add(long).clamp(a + 1, all as i32) - a) as u32) };
        let ((x0, w), (y0, h)) = (part(r.x, r.w, self.w), part(r.y, r.h, self.h));
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for y in y0..y0 + h {
            let i = ((y * self.w + x0) * 4) as usize;
            data.extend_from_slice(&self.data[i..i + (w * 4) as usize]);
        }
        Frame { w, h, data }
    }

    /// Scales to fit, keeping the shape. Never enlarges unless `grow` is set.
    pub fn fit(&self, max_w: u32, max_h: u32, grow: bool) -> Result<Frame> {
        let mut k = (max_w as f64 / self.w as f64).min(max_h as f64 / self.h as f64);
        if !grow { k = k.min(1.0); }
        let (w, h) = (((self.w as f64 * k).round() as u32).max(1), ((self.h as f64 * k).round() as u32).max(1));
        if (w, h) == (self.w, self.h) { return Ok(self.clone()); }
        let src = ImageRef::new(self.w, self.h, &self.data, PixelType::U8x4)?;
        let mut dst = Image::new(w, h, PixelType::U8x4);
        // The unused byte is 0 in many windows. Taken for transparency, as is the rule of this library, it would turn them black.
        Resizer::new().resize(&src, &mut dst, &ResizeOptions::new().use_alpha(false))?;
        Ok(Frame { w, h, data: dst.into_vec() })
    }

    pub fn jpeg(&self, quality: u8) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(self.data.len() / 12);
        jpeg_encoder::Encoder::new(&mut out, quality)
            .encode(&self.data, self.w as u16, self.h as u16, jpeg_encoder::ColorType::Bgra)
            .context("picture could not be compressed")?;
        Ok(out)
    }

    /// Number of pixels that differ clearly, looking at every second one in both directions.
    pub fn difference(&self, other: &Frame) -> usize {
        if (self.w, self.h) != (other.w, other.h) { return usize::MAX; }
        let mut n = 0;
        for y in (0..self.h).step_by(2) {
            let row = (y * self.w * 4) as usize..((y + 1) * self.w * 4) as usize;
            let (a, b) = (&self.data[row.clone()], &other.data[row]);
            if a == b { continue; }
            n += a.chunks_exact(8).zip(b.chunks_exact(8))
                .filter(|(p, q)| (0..3).any(|c| p[c].abs_diff(q[c]) > 12)).count();
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, v: u8) -> Frame { Frame { w, h, data: vec![v; (w * h * 4) as usize] } }

    #[test]
    fn fit_keeps_the_shape_and_never_grows() {
        let f = flat(1920, 1080, 9).fit(1280, 1280, false).unwrap();
        assert_eq!((f.w, f.h), (1280, 720));
        let f = flat(800, 480, 9).fit(1280, 1280, false).unwrap();
        assert_eq!((f.w, f.h), (800, 480));
    }

    #[test]
    fn the_unused_byte_does_not_darken_the_smaller_copy() {
        let mut f = flat(1920, 1080, 180);
        f.data.iter_mut().skip(3).step_by(4).for_each(|b| *b = 0);
        assert!(f.fit(1280, 800, false).unwrap().data.as_chunks::<4>().0.iter().all(|p| p[..3] == [180; 3]));
    }

    #[test]
    fn crop_stays_inside() {
        for (r, size) in [((-30, -10, 40, 40), (10, 30)), ((20, 10, 40, 30), (40, 30)), ((-50, 0, 10, 10), (1, 10)), ((200, 200, 9, 9), (1, 1))] { let f = flat(100, 50, 1).crop(Rect { x: r.0, y: r.1, w: r.2, h: r.3 }); assert_eq!((f.w, f.h), size, "{r:?}"); }
        let f = flat(100, 50, 1).crop(Rect { x: 90, y: 40, w: 40, h: 40 });
        assert_eq!((f.w, f.h, f.data.len()), (10, 10, 400));
    }

    #[test]
    fn difference_counts_changes() {
        let a = flat(40, 40, 10);
        let mut b = a.clone();
        assert_eq!(a.difference(&b), 0);
        b.data[..40 * 4 * 10].fill(200);
        assert_eq!(a.difference(&b), 5 * 20);
    }
}
