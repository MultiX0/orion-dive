//! Pictures for the tests: a desktop drawn by numbers, and measures for how well one came through.
#![allow(dead_code)]

use std::sync::{Mutex, atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst}};

use anyhow::{Result, bail};
use dive_host::{Closed, Controls, Frame, Machine, Media, MouseButton, Power, Sound, Window, keys::Key};
use dive_video::Picture;

/// Always the same numbers for the same start.
pub struct Dice(pub u32);

impl Dice {
    pub fn roll(&mut self, most: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % most
    }
}

pub fn fill(f: &mut Frame, x: u32, y: u32, w: u32, h: u32, rgb: [u8; 3]) {
    for r in y.min(f.h)..(y + h).min(f.h) {
        for c in x.min(f.w)..(x + w).min(f.w) { f.data[((r * f.w + c) * 4) as usize..][..4].copy_from_slice(&[rgb[2], rgb[1], rgb[0], 0]); }
    }
}

/// Strokes as thin as those of small letters, in rows with gaps.
pub fn write(f: &mut Frame, x: u32, y: u32, w: u32, h: u32, ink: [u8; 3], dice: &mut Dice) {
    for top in (y..(y + h).saturating_sub(12)).step_by(17) {
        for left in (x..(x + w).saturating_sub(8)).step_by(8) {
            if dice.roll(6) == 0 { continue; }
            for _ in 0..3 {
                let (a, b) = (dice.roll(6), dice.roll(9));
                if dice.roll(2) == 0 { fill(f, left + a, top + b / 3, 1, 9 - b / 3, ink) } else { fill(f, left, top + b, 6, 1, ink) }
            }
        }
    }
}

/// Windows with text, light and dark, on a coloured ground.
pub fn desk(w: u32, h: u32, seed: u32) -> Frame {
    let (mut f, mut dice) = (Frame { w, h, data: vec![0; (w * h * 4) as usize] }, Dice(seed));
    fill(&mut f, 0, 0, w, h, [38, 60, 92]);
    for (x, y, paper, ink) in [(3, 4, [255; 3], [30; 3]), (45, 14, [30, 31, 36], [220, 220, 210]), (12, 52, [240, 240, 235], [20, 60, 160])] {
        let (x, y, pw, ph) = (w * x / 100, h * y / 100, w / 2, h * 45 / 100);
        fill(&mut f, x, y, pw, ph, paper);
        fill(&mut f, x, y, pw, 22, [70, 110, 190]);
        write(&mut f, x + 6, y + 30, pw.saturating_sub(12), ph.saturating_sub(36), ink, &mut dice);
    }
    f
}

fn light(r: u8, g: u8, b: u8) -> f64 { r as f64 * 0.2126 + g as f64 * 0.7152 + b as f64 * 0.0722 }

/// How near a picture is to its original.
#[derive(Clone, Copy, Debug)]
pub struct Likeness {
    /// Decibels over all colours. The format halves the resolution of colours, so coloured text ends at 33 to 36 however well it is sent.
    pub all: f64,
    /// Decibels for brightness, which carries the letters. Nobody sees a difference above 38.
    pub light: f64,
    /// The part of the contrast at clear edges that is left, 1 for all of it. Blurred letters lose it first.
    pub edges: f64,
}

impl std::fmt::Display for Likeness {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "{:.1} dB, brightness {:.1} dB, {:.1} % of the contrast", self.all, self.light, self.edges * 100.0) }
}

pub fn compare(a: &Frame, b: &Picture) -> Likeness {
    assert_eq!((a.w, a.h), (b.w, b.h));
    let decibels = |sum: f64, n: usize| 10.0 * (255.0f64.powi(2) * n as f64 / sum.max(1e-3)).log10();
    let all: f64 = a.data.as_chunks::<4>().0.iter().zip(b.rgba.as_chunks::<4>().0).map(|(p, q)| (0..3).map(|c| (p[2 - c].abs_diff(q[c]) as f64).powi(2)).sum::<f64>()).sum();
    let old: Vec<f64> = a.data.as_chunks::<4>().0.iter().map(|p| light(p[2], p[1], p[0])).collect();
    let new: Vec<f64> = b.rgba.as_chunks::<4>().0.iter().map(|p| light(p[0], p[1], p[2])).collect();
    let (w, mut kept, mut clear) = (a.w as usize, 0.0, 0.0);
    for i in 0..old.len() - w {
        if i % w == w - 1 { continue; }
        for j in [i + 1, i + w] {
            let (o, n) = (old[j] - old[i], new[j] - new[i]);
            if o.abs() > 40.0 { clear += o.abs(); kept += (n * o.signum()).clamp(0.0, o.abs()); }
        }
    }
    let sum = old.iter().zip(&new).map(|(p, q)| (p - q).powi(2)).sum();
    Likeness { all: decibels(all, old.len() * 3), light: decibels(sum, old.len()), edges: if clear == 0.0 { 1.0 } else { kept / clear } }
}

/// The frame without the last row and column that an odd size loses.
pub fn even(f: &Frame) -> Frame { f.crop(dive_host::Rect { x: 0, y: 0, w: (f.w & !1) as i32, h: (f.h & !1) as i32 }) }

/// A computer whose screen the test draws itself.
pub struct Stage { pub screen: Mutex<Frame>, count: AtomicU64, tells: bool, pub taken: AtomicU32, pub pointer: Mutex<(i32, i32)>, pub broken: AtomicBool, pub closed: Mutex<Option<Closed>> }

impl Stage {
    pub fn new(screen: Frame, tells: bool) -> Self {
        Self { screen: Mutex::new(screen), count: 0.into(), tells, taken: 0.into(), pointer: Mutex::new((5, 5)), broken: false.into(), closed: Mutex::default() }
    }

    pub fn draw(&self, f: impl FnOnce(&mut Frame)) { f(&mut self.screen.lock().unwrap()); self.count.fetch_add(1, SeqCst); }
}

impl Machine for Stage {
    fn size(&self) -> (u32, u32) { let s = self.screen.lock().unwrap(); (s.w, s.h) }
    fn capture(&self) -> Result<Frame> {
        if self.broken.load(SeqCst) { bail!("no picture") }
        if let Some(why) = *self.closed.lock().unwrap() { return Err(why.into()); }
        self.taken.fetch_add(1, SeqCst);
        Ok(self.screen.lock().unwrap().clone())
    }
    fn changes(&self) -> u64 { if self.tells { self.count.load(SeqCst) } else { 0 } }
    fn pointer(&self) -> Result<(i32, i32)> { Ok(*self.pointer.lock().unwrap()) }
    fn move_to(&self, _: i32, _: i32) -> Result<()> { bail!("not here") }
    fn button(&self, _: MouseButton, _: bool) -> Result<()> { bail!("not here") }
    fn scroll(&self, _: i32, _: i32) -> Result<()> { bail!("not here") }
    fn key(&self, _: Key, _: bool) -> Result<()> { bail!("not here") }
    fn type_text(&self, _: &str) -> Result<()> { bail!("not here") }
    fn windows(&self) -> Result<Vec<Window>> { bail!("not here") }
    fn focus(&self, _: u64) -> Result<()> { bail!("not here") }
    fn close(&self, _: u64) -> Result<()> { bail!("not here") }
    fn controls(&self) -> Result<Controls> { bail!("not here") }
    fn open(&self, _: &str) -> Result<String> { bail!("not here") }
    fn power(&self, _: Power) -> Result<()> { bail!("not here") }
    fn sound(&self) -> Result<Sound> { bail!("not here") }
    fn set_sound(&self, _: Option<u8>, _: Option<bool>) -> Result<Sound> { bail!("not here") }
    fn media(&self, _: Media) -> Result<()> { bail!("not here") }
}
