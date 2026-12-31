//! The host's end: how coarse a picture has to be to fit on the line, and what still has to become sharp.

use std::time::Instant;

use anyhow::Result;
use dive_host::Frame;

use crate::{Encoded, View, canvas::{Block, Canvas, STILL}, h264::H264};

/// The quantisers in use. Finer than the first nothing gets visibly better, coarser than the last text cannot be read.
const CRISP: u8 = 20;
const COARSEST: u8 = 42;
/// From here on a difference can be seen, and what stands still is sent once more.
const ROUGH: u8 = 27;
/// The codec improves a still block only when a picture is at least this much finer than what it believes the block to be, and
/// never if it believes 26 or less.
const STEP: u8 = 6;

pub struct Encoder {
    canvas: Canvas,
    codec: H264,
    tally: Tally,
    /// What moving content really took against the guess. A page that is scrolled costs a tenth of a new one.
    factor: f64,
    last: Option<Instant>,
    /// The quantiser of the last picture if it may have left something coarse. The codec leaves a block as it is when the blocks
    /// around it, or this one before, were left with a larger error. The same picture once more repairs that for a few bytes. Else 0.
    again: u8,
}

/// The detail of all blocks by their quantiser: of those that the controller has, and of those that wait. New content waits at 0.
struct Tally { sent: [u64; LEVELS], waits: [u64; LEVELS] }

const LEVELS: usize = COARSEST as usize + 1;

impl Tally {
    fn all(&self) -> u64 { self.sent.iter().chain(&self.waits).sum() }
    fn moving(&self) -> u64 { self.waits[1..].iter().sum() }

    /// The bytes that make coarse blocks finer.
    fn finer(&self, q: u8) -> f64 {
        (ROUGH.max(q + STEP)..=COARSEST).map(|l| (self.sent[l as usize] + self.waits[l as usize]) as f64 * (weight(q) - weight(l))).sum()
    }

    fn size(&self, q: u8, full: bool, factor: f64) -> f64 {
        40.0 + if full { self.all() as f64 * weight(q) } else { (self.waits[0] as f64 + self.moving() as f64 * factor) * weight(q) + self.finer(q) }
    }
}

/// Bytes for one step of detail, measured on desktops full of text.
fn weight(q: u8) -> f64 { 0.0092 * 2f64.powf((CRISP as f64 - q as f64) / 12.0) }

impl Encoder {
    pub fn new() -> Result<Self> { Ok(Self { canvas: Canvas::default(), codec: H264::new()?, tally: count(&[]), factor: 1.0, last: None, again: 0 }) }

    /// Scales `frame` into `view` and compresses it. `full` asks for a picture that needs no earlier one.
    pub fn encode(&mut self, frame: &Frame, view: View, bits_per_second: u32, full: bool) -> Result<Encoded> {
        let now = Instant::now();
        self.look(frame, view, now)?;
        // A tenth of a second on the line for one picture.
        self.compress(bits_per_second as usize / 80, full, now)
    }

    /// Takes over what changed, for the next picture.
    pub(crate) fn look(&mut self, frame: &Frame, view: View, now: Instant) -> Result<bool> {
        let changed = self.canvas.look(frame, view, now)?;
        if changed { self.tally = count(&self.canvas.blocks); }
        Ok(changed)
    }

    /// Something changed that has not been sent.
    pub(crate) fn waits(&self) -> bool { self.tally.waits.iter().any(|d| *d > 0) }

    /// The size of the picture in points. The library gives up on a picture that takes more bytes than this, as noise may.
    pub(crate) fn points(&self) -> usize { self.canvas.planes.w * self.canvas.planes.h }

    /// The least bytes that the next picture will take.
    pub(crate) fn least(&self, full: bool) -> usize { self.tally.size(COARSEST, full || self.canvas.fresh, self.factor) as usize }

    /// The best picture that fits into `room` bytes, or the coarsest.
    pub(crate) fn compress(&mut self, room: usize, full: bool, now: Instant) -> Result<Encoded> {
        if self.last.is_none_or(|t| now - t > STILL) { self.factor = 1.0; }
        self.last = Some(now);
        let (full, room) = (full || self.canvas.fresh, room.min(self.points()));
        let q = (CRISP..=COARSEST).find(|q| self.tally.size(*q, full, self.factor) <= room as f64).unwrap_or(COARSEST);
        let (moving, rest) = (self.tally.moving() as f64 * weight(q) * self.factor, self.tally.size(q, full, 0.0));
        let out = self.send(q, full)?;
        if !out.key && moving > 1000.0 && moving > rest {
            // Gently, because films shrink much faster with the quantiser than text does. The full correction would swing.
            let real = ((out.data.len() as f64 - rest) / moving).max(0.01);
            self.factor = (self.factor * real.powf(0.4)).clamp(0.05, 1.5);
        }
        Ok(out)
    }

    fn coarse(&self) -> bool { [&self.tally.sent, &self.tally.waits].iter().any(|t| t[ROUGH as usize..].iter().any(|d| *d > 0)) }

    /// What stands still and is coarse outweighs what moves. Then a finer picture is worth its bytes.
    pub(crate) fn rough(&self, now: Instant) -> bool {
        let edge = now.checked_sub(STILL).unwrap_or(now);
        if !self.coarse() { return self.again > 0 && self.canvas.blocks.iter().all(|b| b.since <= edge); }
        let still = count(self.canvas.blocks.iter().filter(|b| b.since <= edge));
        still.finer(CRISP) > (self.tally.all() - still.all()) as f64 * weight(CRISP)
    }

    /// A finer picture of what is coarse, at once as fine as it gets if that fits into `room` bytes.
    pub(crate) fn sharpen(&mut self, room: usize) -> Result<Encoded> {
        if !self.coarse() && self.again > 0 { return self.send(self.again, false); }
        let room = room.min(self.points());
        let top = (ROUGH..=COARSEST).rev().find(|l| self.tally.sent[*l as usize] > 0).unwrap_or(COARSEST);
        // What ends just below `ROUGH` would stay there for ever.
        let finer = || (CRISP..=top - STEP).filter(|q| *q <= ROUGH - STEP || *q >= ROUGH);
        let q = finer().find(|q| self.tally.size(*q, false, self.factor) <= room as f64).or(finer().next_back()).unwrap_or(CRISP);
        self.send(q, false)
    }

    fn send(&mut self, q: u8, full: bool) -> Result<Encoded> {
        let p = &mut self.canvas.planes;
        let (w, h) = (p.w as u16, p.h as u16);
        let (key, data) = self.codec.encode(p, q, full)?;
        self.again = if !key && (self.coarse() || self.again > 0 && q >= ROUGH) { q } else { 0 };
        for b in &mut self.canvas.blocks { if key || b.sent == 0 || (b.sent >= ROUGH && b.sent >= q + STEP) { (b.sent, b.moves) = (q, 0); } }
        self.canvas.fresh = false;
        self.tally = count(&self.canvas.blocks);
        Ok(Encoded { key, w, h, data })
    }
}

fn count<'a>(blocks: impl IntoIterator<Item = &'a Block>) -> Tally {
    let mut t = Tally { sent: [0; LEVELS], waits: [0; LEVELS] };
    for b in blocks { *if b.sent > 0 { &mut t.sent[b.sent as usize] } else { &mut t.waits[b.moves as usize] } += b.detail as u64; }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Decoder, Picture};

    const VIEW: View = View { w: 640, h: 400, fps: 30 };

    /// Rows of small strokes, never the same twice.
    fn page() -> Frame {
        let (mut f, mut seed) = (Frame { w: 640, h: 400, data: vec![235; 640 * 400 * 4] }, 9u32);
        for i in 0..640 * 400 / 24 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223).rotate_left(7);
            let at = (i / 80 * 15 + seed as usize % 9) * 640 + i % 80 * 8 + seed as usize / 16 % 5;
            for k in 0..5 { let p = (at + if seed & 1 == 0 { k } else { k * 640 }) * 4; if let Some(p) = f.data.get_mut(p..p + 3) { p.fill(20); } }
        }
        f
    }

    fn spot(f: &mut Frame, x: usize, y: usize) { for r in 0..16 { f.data[((y + r) * 640 + x) * 4..][..64].fill(120); } }
    fn scroll(f: &mut Frame, rows: usize) { f.data.copy_within(rows * 640 * 4.., 0); }

    /// The error of brightness, all of it and that of the worst block.
    fn error(f: &Frame, p: &Picture) -> (f64, f64) {
        let mut blocks = vec![0u64; 40 * 25];
        for (i, (a, b)) in f.data.as_chunks::<4>().0.iter().zip(p.rgba.as_chunks::<4>().0).enumerate() { blocks[i / 640 / 16 * 40 + i % 640 / 16] += (a[1].abs_diff(b[1]) as u64).pow(2); }
        (blocks.iter().sum::<u64>() as f64 / 256e3, *blocks.iter().max().unwrap() as f64 / 256.0)
    }

    #[test]
    fn what_was_coarse_becomes_as_sharp_as_if_sent_at_once() {
        type Step = (u8, fn(&mut Frame));
        let stories: [(&str, &[Step]); 6] = [
            ("nothing between", &[(36, |_| {})]),
            ("a small change, a little finer", &[(36, |_| {}), (31, |f| spot(f, 64, 64))]),
            ("small changes, finer and finer", &[(42, |_| {}), (37, |f| spot(f, 64, 64)), (32, |f| spot(f, 128, 64)), (28, |f| spot(f, 192, 64))]),
            ("scrolled, as coarse as before", &[(36, |_| {}), (36, |f| scroll(f, 48)), (36, |f| scroll(f, 48))]),
            ("scrolled, finer and finer", &[(42, |_| {}), (38, |f| scroll(f, 30)), (33, |f| scroll(f, 30)), (28, |f| scroll(f, 30))]),
            ("scrolled, sharp", &[(36, |_| {}), (20, |f| scroll(f, 48))]),
        ];
        for (name, story) in stories {
            let (mut screen, mut e, mut d, mut p, now) = (page(), Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default(), Instant::now());
            for (i, (q, change)) in story.iter().enumerate() {
                change(&mut screen);
                e.look(&screen, VIEW, now).unwrap();
                d.decode(&e.send(*q, i == 0).unwrap().data, &mut p).unwrap();
            }
            let (before, rough) = (error(&screen, &p), e.rough(now + STILL * 2));
            let mut sizes = Vec::new();
            while e.rough(now + STILL * 2) {
                let fine = e.sharpen(1 << 20).unwrap();
                d.decode(&fine.data, &mut p).unwrap();
                assert!(!fine.key);
                sizes.push(fine.data.len());
                assert!(sizes.len() < 4, "it never ends");
            }
            let after = error(&screen, &p);
            let (mut e, mut d, mut direct) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
            e.look(&screen, VIEW, now).unwrap();
            d.decode(&e.send(CRISP, true).unwrap().data, &mut direct).unwrap();
            let direct = error(&screen, &direct);
            println!("{name}: rough {rough}, error {before:.1?}, after {sizes:?} bytes {after:.1?}, sent at once {direct:.1?}");
            assert!(direct.0 < 4.0 && after.0 < 6.0 && after.1 < 12.0, "{name}");
        }
    }

    #[test]
    fn a_small_animation_does_not_keep_the_rest_coarse() {
        let (mut screen, mut e, start) = (page(), Encoder::new().unwrap(), Instant::now());
        e.look(&screen, VIEW, start).unwrap();
        e.send(38, true).unwrap();
        assert!(!e.rough(start + STILL / 2), "it has just changed");
        let now = start + STILL * 3;
        spot(&mut screen, 320, 160);
        e.look(&screen, VIEW, now).unwrap();
        e.send(38, false).unwrap();
        assert!(e.rough(now));
        // But while nearly everything moves, only the movement counts.
        scroll(&mut screen, 100);
        e.look(&screen, VIEW, now).unwrap();
        e.send(38, false).unwrap();
        assert!(!e.rough(now));
        assert!(e.rough(now + STILL));
        // On a slow line it takes a step at a time and ends.
        let mut steps = 0;
        while e.rough(now + STILL) { e.sharpen(3000).unwrap(); steps += 1; assert!(steps < 5); }
        assert!(e.tally.sent[ROUGH as usize..].iter().all(|d| *d == 0));
        println!("{steps} steps");
    }

    #[test]
    fn typing_teaches_nothing_and_scrolling_does() {
        let (mut screen, mut e, mut now) = (page(), Encoder::new().unwrap(), Instant::now());
        e.look(&screen, VIEW, now).unwrap();
        e.compress(1 << 20, true, now).unwrap();
        let fresh = |f: &Frame, room: usize, now: Instant| { let mut e = Encoder::new().unwrap(); e.look(f, VIEW, now).unwrap(); e.compress(room, true, now).unwrap().data.len() };
        for i in 0..30 {
            now += STILL / 2;
            for r in 0..9 { screen.data[((100 + r) * 640 + 20 + i * 8 + r % 5) * 4] = 0; }
            e.look(&screen, VIEW, now).unwrap();
            assert!(e.compress(12_000, false, now).unwrap().data.len() < 1000);
        }
        // Everything new at once. It may not become larger than for somebody who sees it for the first time.
        now += STILL / 2;
        for p in screen.data.as_chunks_mut::<4>().0 { p[..3].iter_mut().for_each(|c| *c = 255 - *c); }
        e.look(&screen, VIEW, now).unwrap();
        let (typed, first) = (e.compress(12_000, false, now).unwrap().data.len(), fresh(&screen, 12_000, now));
        let mut sizes = Vec::new();
        for _ in 0..14 {
            now += STILL / 8;
            scroll(&mut screen, 16);
            e.look(&screen, VIEW, now).unwrap();
            sizes.push(e.compress(12_000, false, now).unwrap().data.len());
        }
        println!("after typing {typed} bytes, for a new viewer {first}; scrolling {sizes:?}, factor {:.2}", e.factor);
        assert!(typed < first * 5 / 4);
        assert!(e.factor < 0.6 && sizes.iter().all(|s| *s < 20_000));
    }

    #[test]
    fn the_size_follows_the_room() {
        let (screen, now) = (page(), Instant::now());
        let mut last = usize::MAX;
        for room in [200_000, 60_000, 40_000, 25_000, 1000] {
            let mut e = Encoder::new().unwrap();
            e.look(&screen, VIEW, now).unwrap();
            assert!(e.waits());
            let least = e.least(true);
            let out = e.compress(room, true, now).unwrap();
            println!("room for {room}: {} bytes, at least {least}", out.data.len());
            assert!(out.data.len() <= last && !e.waits());
            last = out.data.len();
        }
    }

    /// On a slow line it goes a step at a time, and the codec passes over some blocks in each of them.
    #[test]
    fn no_block_stays_coarse() {
        let (screen, now) = (crate::common::desk(640, 400, 16), Instant::now());
        let (mut e, mut d, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
        e.look(&screen, VIEW, now).unwrap();
        for q in [42, 36, 30, 21] { d.decode(&e.send(q, q == 42).unwrap().data, &mut p).unwrap(); }
        let (before, mut more) = (error(&screen, &p), Vec::new());
        assert!(!e.rough(now + STILL / 2));
        while e.rough(now + STILL) {
            let out = e.sharpen(3000).unwrap();
            d.decode(&out.data, &mut p).unwrap();
            more.push(out.data.len());
            assert!(more.len() < 3, "it never ends");
        }
        println!("error {before:.1?}, after {more:?} bytes {:.1?}", error(&screen, &p));
        assert!(error(&screen, &p).1 < 20.0);
    }

    /// The codec refuses a picture that takes more than a byte for a point, and it would do so again after every new start.
    #[test]
    fn noise_in_a_small_view_gets_through() {
        let (mut dice, mut screen, now) = (crate::common::Dice(7), page(), Instant::now());
        let mut e = Encoder::new().unwrap();
        for full in [true, false, false] {
            screen.data.iter_mut().for_each(|b| *b = dice.roll(256) as u8);
            e.look(&screen, VIEW, now).unwrap();
            println!("{} bytes", e.compress(10_000_000, full, now).unwrap().data.len());
        }
    }
}
