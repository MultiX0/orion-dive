//! What the controller sees: the screen scaled into the view. It is brought up to date piece by piece, so that a typed letter
//! costs the work of a letter and not of a whole screen.

use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use dive_host::Frame;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::{Image, ImageRef}};
use yuv::{BufferStoreMut, YuvConversionMode, YuvPlanarImageMut, YuvRange, YuvStandardMatrix, bgra_to_yuv420};

use crate::{View, h264::{LARGEST, Planes, SMALLEST}};

/// H.264 decides everything in blocks of this side.
const SIDE: usize = 16;
/// Changes that are fewer rows apart are drawn together.
const GAP: usize = 32;
/// The detail of a block of one colour, which takes some bits too.
const PLAIN: u32 = 64;
/// What has not changed for this long stands still.
pub const STILL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy)]
pub struct Block {
    /// The steps between neighbouring points added up, a measure of what there is to compress. Never 0.
    pub detail: u32,
    /// The quantiser it was sent with, 0 while the controller has not seen it.
    pub sent: u8,
    /// When it changed.
    pub since: Instant,
    /// While it changes again and again, like a film or a page that is scrolled: the quantiser of what it showed before. Else 0.
    pub moves: u8,
}

/// A piece of the screen, the ends not included.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part { x0: usize, x1: usize, y0: usize, y1: usize }

#[derive(Default)]
pub struct Canvas {
    screen: Option<Frame>,
    pub planes: Planes,
    pub blocks: Vec<Block>,
    /// Begun anew. The controller has nothing that this could build upon.
    pub fresh: bool,
    /// Points of the screen for one of the view, from left to right and from top to bottom.
    k: (f64, f64),
    scaler: Resizer,
    pixels: Vec<u8>,
    drawn: Planes,
}

/// The size of the picture: it fits into the view and keeps the shape, is never larger than the screen, and its sides are even.
pub fn fit(screen: (u32, u32), view: (u32, u32)) -> (usize, usize) {
    let most = if screen.0 >= screen.1 { LARGEST } else { (LARGEST.1, LARGEST.0) };
    let (w, h) = (screen.0 as f64, screen.1 as f64);
    let k = (view.0.min(most.0) as f64 / w).min(view.1.min(most.1) as f64 / h).min(1.0);
    // Only here a picture can become larger than the view or the screen: the codec takes nothing smaller.
    let k = k.max(SMALLEST as f64 / w.min(h));
    let side = |v: f64, most: u32| ((v * k / 2.0 + 0.499) as u32 * 2).clamp(SMALLEST, most) as usize;
    (side(w, most.0), side(h, most.1))
}

impl Canvas {
    /// Takes over what changed. False when the view shows the same as before.
    pub fn look(&mut self, frame: &Frame, view: View, now: Instant) -> Result<bool> {
        let (fw, fh) = (frame.w as usize, frame.h as usize);
        ensure!(fw > 0 && fh > 0 && frame.data.len() == fw * fh * 4, "the captured picture is not complete");
        let (w, h) = fit((frame.w, frame.h), (view.w, view.h));
        let same = (self.planes.w, self.planes.h) == (w, h);
        let parts = match &mut self.screen {
            Some(old) if same && (old.w, old.h) == (frame.w, frame.h) => take_over(old, frame),
            _ => {
                (self.screen, self.fresh) = (Some(frame.clone()), true);
                self.planes = Planes::new(w, h);
                self.blocks = vec![Block { detail: PLAIN, sent: 0, since: now, moves: 0 }; w.div_ceil(SIDE) * h.div_ceil(SIDE)];
                // An odd screen loses its last row or column. Scaling by a hair would blur all of its text.
                self.k = if (w, h) == (fw & !1, fh & !1) { (1.0, 1.0) } else { (fw as f64 / w as f64, fh as f64 / h as f64) };
                self.draw(Part { x0: 0, x1: fw, y0: 0, y1: fh }, now)?;
                return Ok(true);
            }
        };
        let mut changed = false;
        for part in parts { changed |= self.draw(part, now)?; }
        Ok(changed)
    }

    /// Draws the blocks that a piece of the screen shows up in. False when they look as before.
    fn draw(&mut self, part: Part, now: Instant) -> Result<bool> {
        let Some(screen) = &self.screen else { return Ok(false) };
        let (w, h) = (self.planes.w, self.planes.h);
        let scaled = self.k != (1.0, 1.0);
        // The filter mixes points from three steps around.
        let reach = |from: usize, to: usize, k: f64, most: usize| {
            let r = if scaled { 4.0 / k.min(1.0) } else { 0.0 };
            let first = ((from as f64 / k - r).max(0.0) as usize).min(most - 1) / SIDE * SIDE;
            (first, ((to as f64 / k + r).ceil() as usize).next_multiple_of(SIDE).clamp(first + 2, most))
        };
        let ((mut x0, x1), (y0, y1)) = (reach(part.x0, part.x1, self.k.0, w), reach(part.y0, part.y1, self.k.1, h));
        // The conversion of colours passes over the last rows of the screen without a word when they do not begin at the left.
        if !scaled && y1 == screen.h as usize { x0 = 0; }
        let (pw, ph) = (x1 - x0, y1 - y0);

        let row = screen.w as usize * 4;
        let (pixels, row) = if scaled {
            self.pixels.resize((pw * ph * 4).max(self.pixels.len()), 0);
            let from = ImageRef::new(screen.w, screen.h, &screen.data, PixelType::U8x4)?;
            let mut to = Image::from_slice_u8(pw as u32, ph as u32, &mut self.pixels[..pw * ph * 4], PixelType::U8x4)?;
            let (left, top) = (x0 as f64 * self.k.0, y0 as f64 * self.k.1);
            let (wide, high) = ((pw as f64 * self.k.0).min(screen.w as f64 - left), (ph as f64 * self.k.1).min(screen.h as f64 - top));
            // Of all filters this one keeps small letters dark and even. The fourth byte means nothing.
            let how = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3)).use_alpha(false).crop(left, top, wide, high);
            self.scaler.resize(&from, &mut to, &how)?;
            (&self.pixels[..], pw * 4)
        } else {
            (&screen.data[y0 * row + x0 * 4..], row)
        };

        let to = &mut self.drawn;
        if to.y.len() < pw * ph { *to = Planes::new(pw, ph); }
        let mut to = YuvPlanarImageMut {
            y_plane: BufferStoreMut::Borrowed(&mut to.y[..pw * ph]), y_stride: pw as u32,
            u_plane: BufferStoreMut::Borrowed(&mut to.u[..pw * ph / 4]), u_stride: pw as u32 / 2,
            v_plane: BufferStoreMut::Borrowed(&mut to.v[..pw * ph / 4]), v_stride: pw as u32 / 2,
            width: pw as u32, height: ph as u32,
        };
        bgra_to_yuv420(&mut to, pixels, row as u32, RANGE, MATRIX, YuvConversionMode::Balanced)?;

        let mut changed = false;
        for y in (y0..y1).step_by(SIDE) {
            for x in (x0..x1).step_by(SIDE) {
                if !self.take_block(x, y, x - x0, y - y0, pw) { continue; }
                changed = true;
                let (i, detail) = (y / SIDE * w.div_ceil(SIDE) + x / SIDE, self.detail(x, y));
                let old = self.blocks[i];
                self.blocks[i] = Block { detail, sent: 0, since: now, moves: if now - old.since < STILL { old.sent.max(old.moves) } else { 0 } };
            }
        }
        Ok(changed)
    }

    /// Copies one block out of the drawn piece, where it lies at (px, py). False when it is the same.
    fn take_block(&mut self, x: usize, y: usize, px: usize, py: usize, pw: usize) -> bool {
        let (w, bw, bh) = (self.planes.w, SIDE.min(self.planes.w - x), SIDE.min(self.planes.h - y));
        let mut changed = false;
        for (old, new, half) in [(&mut self.planes.y, &self.drawn.y, 0), (&mut self.planes.u, &self.drawn.u, 1), (&mut self.planes.v, &self.drawn.v, 1)] {
            for r in 0..bh >> half {
                let (a, b, n) = (((y >> half) + r) * (w >> half) + (x >> half), ((py >> half) + r) * (pw >> half) + (px >> half), bw >> half);
                let (old, new) = (&mut old[a..a + n], &new[b..b + n]);
                if old != new { old.copy_from_slice(new); changed = true; }
            }
        }
        changed
    }

    fn detail(&self, x: usize, y: usize) -> u32 {
        let steps = |p: &[u8], w: usize, x: usize, y: usize, bw: usize, bh: usize| {
            let row = |r: usize| &p[(y + r) * w + x..][..bw];
            let along = (0..bh).map(|r| row(r).windows(2).map(|p| p[0].abs_diff(p[1]) as u32).sum::<u32>()).sum::<u32>();
            along + (1..bh).map(|r| row(r - 1).iter().zip(row(r)).map(|(p, q)| p.abs_diff(*q) as u32).sum::<u32>()).sum::<u32>()
        };
        let p = &self.planes;
        let (bw, bh) = (SIDE.min(p.w - x), SIDE.min(p.h - y));
        PLAIN + steps(&p.y, p.w, x, y, bw, bh) + [&p.u, &p.v].map(|c| steps(c, p.w / 2, x / 2, y / 2, bw / 2, bh / 2)).iter().sum::<u32>()
    }
}

pub const RANGE: YuvRange = YuvRange::Full;
pub const MATRIX: YuvStandardMatrix = YuvStandardMatrix::Bt709;

/// Brings the old screen up to date and tells where it differed.
fn take_over(old: &mut Frame, new: &Frame) -> Vec<Part> {
    // Sixteen points at once, a comparison of whole cache lines.
    const STEP: usize = 64;
    let row = new.w as usize * 4;
    let mut parts: Vec<Part> = Vec::new();
    for (y, (a, b)) in old.data.chunks_exact_mut(row).zip(new.data.chunks_exact(row)).enumerate() {
        if a == b { continue; }
        let mut differ = a.chunks(STEP).zip(b.chunks(STEP)).enumerate().filter(|(_, (p, q))| p != q).map(|(i, _)| i);
        let Some(first) = differ.next() else { continue };
        let last = differ.next_back().unwrap_or(first);
        let (from, to) = (first * STEP, ((last + 1) * STEP).min(row));
        a[from..to].copy_from_slice(&b[from..to]);
        let (x0, x1) = (from / 4, to / 4);
        match parts.last_mut() {
            Some(p) if y < p.y1 + GAP => (p.x0, p.x1, p.y1) = (p.x0.min(x0), p.x1.max(x1), y + 1),
            _ => parts.push(Part { x0, x1, y0: y, y1: y + 1 }),
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_fits_keeps_the_shape_and_is_even() {
        for (screen, view, want) in [
            ((1920, 1080), (1280, 720), (1280, 720)),
            ((1920, 1080), (800, 480), (800, 450)),
            ((1280, 800), (1280, 800), (1280, 800)),
            // Never enlarged, and an odd screen is cut and not scaled.
            ((1280, 800), (3000, 3000), (1280, 800)),
            ((1367, 769), (3000, 3000), (1366, 768)),
            // A phone held upright.
            ((1920, 1080), (1080, 2400), (1080, 608)),
            ((1080, 1920), (1280, 720), (404, 720)),
            // More than the codec takes.
            ((7680, 4320), (7680, 4320), (3840, 2160)),
            ((2160, 7680), (9999, 9999), (1080, 3840)),
            // Less than the codec takes, and nonsense.
            ((1280, 800), (0, 0), (26, 16)),
            ((1, 1), (800, 480), (16, 16)),
            ((9000, 3), (800, 480), (3840, 16)),
        ] {
            assert_eq!(fit(screen, view), want, "{screen:?} in {view:?}");
        }
        for w in (1..4000).step_by(37) {
            for v in (1..2500).step_by(91) {
                let (a, b) = fit((w, 1080), (v, 700));
                assert!(a % 2 == 0 && b % 2 == 0 && a >= 16 && b >= 16);
                assert!(a == 16 || b == 16 || (a as u32 <= v.min(w) && b <= 700), "{w} in {v}: {a} x {b}");
            }
        }
    }

    /// Always the same numbers for the same start.
    fn dice(seed: &mut u32) -> usize {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223).rotate_left(7);
        *seed as usize
    }

    #[test]
    fn a_picture_drawn_in_pieces_looks_like_one_drawn_at_once() {
        let mut seed = 7;
        for (size, view) in [((641u32, 367u32), (4000, 4000)), ((640, 400), (4000, 4000)), ((640, 400), (333, 1000)), ((701, 399), (640, 200)), ((320, 200), (50, 50)), ((9, 13), (99, 99))] {
            let view = View { w: view.0, h: view.1, fps: 30 };
            let mut frame = Frame { w: size.0, h: size.1, data: (0..size.0 * size.1 * 4).map(|_| dice(&mut seed) as u8).collect() };
            let (mut canvas, start) = (Canvas::default(), Instant::now());
            assert!(canvas.look(&frame, view, start).unwrap());
            for _ in 0..40 {
                let (w, h) = (size.0 as usize, size.1 as usize);
                for _ in 0..dice(&mut seed) % 4 {
                    let (x, y) = (dice(&mut seed) % w, dice(&mut seed) % h);
                    let (pw, ph) = (1 + dice(&mut seed) % 40, 1 + dice(&mut seed) % 40);
                    let colour = [dice(&mut seed) as u8, dice(&mut seed) as u8, dice(&mut seed) as u8, 0];
                    for r in y..(y + ph).min(h) { for c in x..(x + pw).min(w) { frame.data[(r * w + c) * 4..][..4].copy_from_slice(&colour); } }
                }
                canvas.look(&frame, view, start).unwrap();
            }
            let mut fresh = Canvas::default();
            fresh.look(&frame, view, start).unwrap();
            let (a, b) = (&canvas.planes, &fresh.planes);
            for (p, q) in [(&a.y, &b.y), (&a.u, &b.u), (&a.v, &b.v)] {
                // The weights of the filter are rounded, so a few points are off by one step. Without scaling there is no excuse.
                let off = p.iter().zip(q.iter()).filter(|(p, q)| p != q).count();
                assert!(off <= if canvas.k == (1.0, 1.0) { 0 } else { p.len() / 100 }, "{size:?}: {off} of {}", p.len());
                assert!(p.iter().zip(q.iter()).all(|(p, q)| p.abs_diff(*q) <= 1), "{size:?}");
            }
            assert!(canvas.blocks.iter().enumerate().all(|(i, b)| b.detail == canvas.detail(i % a.w.div_ceil(SIDE) * SIDE, i / a.w.div_ceil(SIDE) * SIDE)));
        }
    }

    #[test]
    fn only_what_changed_waits() {
        let view = View { w: 640, h: 400, fps: 30 };
        let mut frame = Frame { w: 1280, h: 800, data: vec![90; 1280 * 800 * 4] };
        let (mut canvas, now) = (Canvas::default(), Instant::now());
        canvas.look(&frame, view, now).unwrap();
        for b in &mut canvas.blocks { b.sent = 20; }
        assert!(!canvas.look(&frame, view, now).unwrap());
        // The fourth byte of a point means nothing.
        frame.data.iter_mut().skip(3).step_by(4).for_each(|b| *b = 7);
        assert!(!canvas.look(&frame, view, now).unwrap());
        // One point in the middle of the block in column 5 and row 3 of the smaller picture.
        frame.data[(3 * 32 + 16) * 1280 * 4 + (5 * 32 + 16) * 4] = 255;
        assert!(canvas.look(&frame, view, now).unwrap());
        assert_eq!(canvas.blocks.iter().enumerate().filter(|(_, b)| b.sent == 0).map(|(i, _)| i).collect::<Vec<_>>(), [3 * 40 + 5]);
    }

    #[test]
    fn a_broken_frame_is_refused() {
        for (w, h, len) in [(100, 100, 100 * 100 * 4 - 1), (0, 0, 0), (100, 0, 0), (10, 10, 500)] {
            assert!(Canvas::default().look(&Frame { w, h, data: vec![0; len] }, View { w: 100, h: 100, fps: 30 }, Instant::now()).is_err());
        }
    }
}
