//! Pictures of the screen. The compositor is asked for the first picture in which something has changed. So the news of a change brings the picture along,
//! and nothing is copied while the screen stands still.

use std::{sync::Arc, time::{Duration, Instant}};

use anyhow::{Context, Result, anyhow, bail};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, protocol::{wl_buffer::WlBuffer, wl_output::Transform, wl_shm::{Format, WlShm}}};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{Event, Flags, ZwlrScreencopyFrameV1};

use super::{super::memory::Memory, wire::{PATIENCE, State, Wire, sideways}};
use crate::Frame;

/// After a refusal the compositor is left alone for so long. The screen is off then, for example.
pub const REST: Duration = Duration::from_millis(250);
/// Nearly every picture is there sooner.
const SLOW: Duration = Duration::from_millis(100);

/// There is a screen, but the compositor gives no picture of it, because it is switched off.
#[derive(Debug)]
pub struct Dark;

impl std::fmt::Display for Dark { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("the screen is switched off") } }
impl std::error::Error for Dark {}

/// How the bytes of a picture lie in memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout { pub format: Format, pub w: u32, pub h: u32, pub stride: u32 }

pub struct Sheet { pub memory: Memory, pub buffer: WlBuffer, pub layout: Layout }

impl Sheet {
    pub fn new(shm: &WlShm, layout: Layout, qh: &QueueHandle<State>) -> Result<Self> {
        let size = layout.stride as usize * layout.h as usize;
        let (memory, file) = Memory::new(size)?;
        let pool = shm.create_pool(std::os::fd::AsFd::as_fd(&file), size as i32, qh, ());
        let buffer = pool.create_buffer(0, layout.w as i32, layout.h as i32, layout.stride as i32, layout.format, qh, ());
        pool.destroy();
        Ok(Self { memory, buffer, layout })
    }
}

impl Drop for Sheet { fn drop(&mut self) { self.buffer.destroy(); } }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Errand {
    /// Comes back with the next change.
    Watch,
    /// Comes back with the next picture in any case. When the watch has not come back before it, nothing has changed.
    Probe,
}

/// A picture that was asked for. `since` is when the compositor got the memory for it.
struct Shot { frame: ZwlrScreencopyFrameV1, sheet: Option<Arc<Sheet>>, layout: Option<Layout>, flags: Flags, since: Option<Instant> }

#[derive(Clone)]
struct Taken { sheet: Arc<Sheet>, upside_down: bool, when: Instant }

#[derive(Default)]
pub struct Eye {
    newest: Option<Taken>,
    spare: Option<Arc<Sheet>>,
    watch: Option<Shot>,
    probe: Option<Shot>,
    probes: u64,
    drawn: u64,
    /// Probes that have really come back with a picture.
    pub pictures: u64,
    refused: Option<Instant>,
}

impl Eye {
    /// Whether the compositor has nothing to show, as far as is known since `start` or a moment longer.
    pub fn is_refused(&self, start: Instant) -> bool { self.refused.is_some_and(|t| t >= start || t.elapsed() < REST) }

    /// What `pictures` will be after `n` probes that are asked for only now.
    pub fn pictures_from_now(&self, n: u64) -> u64 { self.pictures + self.probe.is_some() as u64 + n }

    fn shot(&mut self, errand: Errand) -> &mut Option<Shot> { match errand { Errand::Watch => &mut self.watch, Errand::Probe => &mut self.probe } }

    /// The screen has another size or stands another way. What was asked for would not fit any more.
    pub fn forget(&mut self) {
        for shot in [self.watch.take(), self.probe.take()].into_iter().flatten() { shot.frame.destroy(); }
        (self.newest, self.spare, self.refused) = (None, None, None);
        self.probes += 1;
        self.drawn += 1;
    }
}

impl State {
    /// Asks for a picture, unless that has been done already.
    pub fn ask(&mut self, errand: Errand, qh: &QueueHandle<Self>) {
        let Some(output) = self.screen().map(|o| o.wl.clone()) else { return };
        if self.eye.shot(errand).is_some() || self.eye.refused.is_some_and(|t| t.elapsed() < REST) { return; }
        let frame = match errand {
            Errand::Watch => self.tools.pictures.capture_output(0, &output, qh, errand),
            // The smallest part is enough, because nobody looks at it.
            Errand::Probe => self.tools.pictures.capture_output_region(0, &output, 0, 0, 4, 4, qh, errand),
        };
        *self.eye.shot(errand) = Some(Shot { frame, sheet: None, layout: None, flags: Flags::empty(), since: None });
    }

    /// The compositor has said what the memory has to look like.
    fn fill(&mut self, errand: Errand, qh: &QueueHandle<Self>) {
        let Some(layout) = self.eye.shot(errand).as_ref().and_then(|s| s.layout) else { return self.refuse(errand) };
        let ready = self.eye.spare.take_if(|s| errand == Errand::Watch && s.layout == layout && Arc::strong_count(s) == 1);
        let sheet = match ready.map_or_else(|| Sheet::new(&self.tools.shm, layout, qh).map(Arc::new), Ok) {
            Ok(sheet) => sheet,
            Err(e) => { eprintln!("no memory for a picture of the screen: {e:#}"); return self.refuse(errand); }
        };
        let Some(shot) = self.eye.shot(errand) else { return };
        match errand { Errand::Watch => shot.frame.copy_with_damage(&sheet.buffer), Errand::Probe => shot.frame.copy(&sheet.buffer) }
        (shot.sheet, shot.since) = (Some(sheet), Some(Instant::now()));
    }

    fn done(&mut self, errand: Errand) {
        let Some(shot) = self.eye.shot(errand).take() else { return };
        shot.frame.destroy();
        self.eye.refused = None;
        if errand == Errand::Probe { self.eye.probes += 1; self.eye.pictures += 1; return; }
        let Some(sheet) = shot.sheet else { return };
        let old = self.eye.newest.replace(Taken { sheet, upside_down: shot.flags.contains(Flags::YInvert), when: Instant::now() });
        if let Some(old) = old { self.eye.spare = Some(old.sheet); }
        self.eye.drawn += 1;
    }

    fn refuse(&mut self, errand: Errand) {
        if let Some(shot) = self.eye.shot(errand).take() { shot.frame.destroy(); }
        self.eye.refused = Some(Instant::now());
    }
}

/// Grows when something was drawn. Nothing is asked of the compositor while nobody reads this.
pub fn changes(wire: &Wire) -> u64 {
    let mut state = wire.state();
    let (count, asleep, new) = (state.eye.drawn, state.eye.watch.is_none(), state.looked_at(&wire.qh));
    // What is drawn from now on, and what was drawn since the last picture, comes back with this one.
    if asleep { state.ask(Errand::Watch, &wire.qh); }
    drop(state);
    if asleep || new { let _ = wire.flush(); }
    count
}

pub fn capture(wire: &Wire) -> Result<Frame> {
    wire.state().looked_at(&wire.qh);
    let (start, mark, mut goal) = (Instant::now(), wire.mark()?, None);
    let mut look = |s: &mut State| {
        let Some((transform, round)) = s.screen().map(|o| (o.transform, o.round)) else { return Some(Err(anyhow!("no screen is switched on"))) };
        let eye = &s.eye;
        if eye.is_refused(start) { return Some(Err(Dark.into())); }
        // A watch that has seen a few rounds pass without a word means that nothing was drawn, not even before it began.
        let still = || s.heard(mark) && eye.watch.as_ref().and_then(|w| w.since).is_some_and(|t| t.elapsed() > 3 * round);
        // And a screen shows every picture for at least one round, so the one from a moment ago is still what stands on it.
        let current = |t: &Taken| t.when >= start || t.when.elapsed() < round + Duration::from_millis(4) || goal.is_some_and(|g| eye.probes >= g) || still();
        if let Some(t) = eye.newest.clone().filter(current) { return Some(Ok((t, transform))); }
        if eye.newest.is_some() && !s.heard(mark) { return None; }
        if goal.is_none() || eye.watch.is_none() && eye.probe.is_none() {
            s.ask(Errand::Watch, &wire.qh);
            s.ask(Errand::Probe, &wire.qh);
            goal = Some(s.eye.probes + 1);
            let _ = wire.flush();
        }
        None
    };
    let mut found = wire.wait(SLOW, &mut look);
    while found.is_none() && !wire.state().gone && start.elapsed() < PATIENCE {
        // Right after a screen was switched on again, sway believes that a new picture is already on its way, and draws none before something changes.
        wire.state().push(&wire.qh);
        wire.flush()?;
        found = wire.wait(SLOW, &mut look);
    }
    let (taken, transform) = found.context("the desktop gives no picture")??;
    picture(&taken, transform)
}

fn picture(taken: &Taken, transform: Transform) -> Result<Frame> {
    // SAFETY: the compositor is through with it, and it gets it again only when nobody else holds it.
    let data = unsafe { taken.sheet.memory.bytes() };
    upright(data, taken.sheet.layout, taken.upside_down, transform)
}

impl Dispatch<ZwlrScreencopyFrameV1, Errand> for State {
    fn event(state: &mut Self, frame: &ZwlrScreencopyFrameV1, event: Event, errand: &Errand, _: &Connection, qh: &QueueHandle<Self>) {
        let Some(shot) = state.eye.shot(*errand).as_mut().filter(|s| s.frame.id() == frame.id()) else { return };
        match event {
            Event::Buffer { format: WEnum::Value(format), width: w, height: h, stride } => shot.layout = Some(Layout { format, w, h, stride }),
            Event::Flags { flags: WEnum::Value(flags) } => shot.flags = flags,
            Event::BufferDone => state.fill(*errand, qh),
            Event::Ready { .. } => state.done(*errand),
            Event::Failed => state.refuse(*errand),
            _ => {}
        }
    }
}

/// Blue, green, red and an unused byte, the way up as people see it.
pub fn upright(raw: &[u8], l: Layout, upside_down: bool, transform: Transform) -> Result<Frame> {
    let ten = |v: u32, shifts: [u32; 3]| { let [b, g, r] = shifts.map(|s| (v >> s) as u8); [b, g, r, 0] };
    match l.format {
        Format::Argb8888 | Format::Xrgb8888 => Ok(turn(raw, l, upside_down, transform, |p: [u8; 4]| p)),
        Format::Abgr8888 | Format::Xbgr8888 => Ok(turn(raw, l, upside_down, transform, |[r, g, b, _]: [u8; 4]| [b, g, r, 0])),
        Format::Rgba8888 | Format::Rgbx8888 => Ok(turn(raw, l, upside_down, transform, |[_, b, g, r]: [u8; 4]| [b, g, r, 0])),
        Format::Bgra8888 | Format::Bgrx8888 => Ok(turn(raw, l, upside_down, transform, |[_, r, g, b]: [u8; 4]| [b, g, r, 0])),
        Format::Rgb888 => Ok(turn(raw, l, upside_down, transform, |[b, g, r]: [u8; 3]| [b, g, r, 0])),
        Format::Bgr888 => Ok(turn(raw, l, upside_down, transform, |[r, g, b]: [u8; 3]| [b, g, r, 0])),
        // Colours of ten bits, as on some screens for work with pictures.
        Format::Argb2101010 | Format::Xrgb2101010 => Ok(turn(raw, l, upside_down, transform, |p| ten(u32::from_le_bytes(p), [2, 12, 22]))),
        Format::Abgr2101010 | Format::Xbgr2101010 => Ok(turn(raw, l, upside_down, transform, |p| ten(u32::from_le_bytes(p), [22, 12, 2]))),
        Format::Rgb565 => Ok(turn(raw, l, upside_down, transform, |p| {
            let v = u16::from_le_bytes(p);
            let (r, g, b) = (v >> 11, v >> 5 & 63, v & 31);
            [(b << 3 | b >> 2) as u8, (g << 2 | g >> 4) as u8, (r << 3 | r >> 2) as u8, 0]
        })),
        f => bail!("the colours of this screen are not supported: {f:?}"),
    }
}

fn turn<const N: usize>(raw: &[u8], l: Layout, upside_down: bool, transform: Transform, pixel: impl Fn([u8; N]) -> [u8; 4]) -> Frame {
    let (w, h) = if sideways(transform) { (l.h, l.w) } else { (l.w, l.h) };
    let mut data = vec![0; w as usize * h as usize * 4];
    // The place in the memory grows by the same amount from one point to the next, whichever way the screen stands.
    let at = |x: i64, y: i64| {
        let (right, down) = (w as i64 - 1 - x, h as i64 - 1 - y);
        let (cx, cy) = match transform {
            Transform::_90 => (y, right), Transform::_180 => (right, down), Transform::_270 => (down, x),
            Transform::Flipped => (right, y), Transform::Flipped90 => (y, x), Transform::Flipped180 => (x, down), Transform::Flipped270 => (down, right),
            _ => (x, y),
        };
        let cy = if upside_down { l.h as i64 - 1 - cy } else { cy };
        cy * l.stride as i64 + cx * N as i64
    };
    let (start, over, below) = (at(0, 0), at(1, 0) - at(0, 0), at(0, 1) - at(0, 0));
    for (y, row) in data.chunks_exact_mut(w as usize * 4).enumerate() {
        let from = start + y as i64 * below;
        if over == N as i64 {
            let from = from as usize;
            for (to, p) in row.as_chunks_mut::<4>().0.iter_mut().zip(raw[from..from + w as usize * N].as_chunks::<N>().0) { *to = pixel(*p); }
        } else {
            for (x, to) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let i = (from + x as i64 * over) as usize;
                if let Some(p) = raw[i..].first_chunk::<N>() { *to = pixel(*p); }
            }
        }
    }
    Frame { w, h, data }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of three by two points, in the memory of a screen that stands the other way.
    fn seen(transform: Transform, raw: &[u8], w: u32, h: u32) -> Vec<u8> {
        let l = Layout { format: Format::Xbgr8888, w, h, stride: w * 4 + 4 };
        let mut memory = Vec::new();
        for row in raw.chunks(w as usize) { for v in row { memory.extend([*v, 0, 0, 0]); } memory.extend([99; 4]); }
        let f = upright(&memory, l, false, transform).unwrap();
        assert_eq!((f.w, f.h), (3, 2));
        f.data.chunks(4).map(|p| p[2]).collect()
    }

    #[test]
    fn pictures_stand_upright_whichever_way_the_screen_is_turned() {
        let right = [1, 2, 3, 4, 5, 6];
        assert_eq!(seen(Transform::Normal, &right, 3, 2), right);
        assert_eq!(seen(Transform::_180, &[6, 5, 4, 3, 2, 1], 3, 2), right);
        assert_eq!(seen(Transform::Flipped, &[3, 2, 1, 6, 5, 4], 3, 2), right);
        assert_eq!(seen(Transform::Flipped180, &[4, 5, 6, 1, 2, 3], 3, 2), right);
        assert_eq!(seen(Transform::_90, &[3, 6, 2, 5, 1, 4], 2, 3), right);
        assert_eq!(seen(Transform::_270, &[4, 1, 5, 2, 6, 3], 2, 3), right);
        assert_eq!(seen(Transform::Flipped90, &[1, 4, 2, 5, 3, 6], 2, 3), right);
        assert_eq!(seen(Transform::Flipped270, &[6, 3, 5, 2, 4, 1], 2, 3), right);
    }

    #[test]
    fn every_order_of_colours_comes_out_the_same() {
        let (r, g, b) = (200u32, 100u32, 48u32);
        let four = |v: u32| v.to_le_bytes().to_vec();
        for (format, raw) in [
            (Format::Xrgb8888, four(r << 16 | g << 8 | b)), (Format::Xbgr8888, four(b << 16 | g << 8 | r)), (Format::Rgbx8888, four(r << 24 | g << 16 | b << 8)),
            (Format::Bgrx8888, four(b << 24 | g << 16 | r << 8)), (Format::Rgb888, vec![48, 100, 200]), (Format::Bgr888, vec![200, 100, 48]),
            (Format::Xrgb2101010, four(r << 22 | g << 12 | b << 2)), (Format::Xbgr2101010, four(b << 22 | g << 12 | r << 2)),
        ] {
            let l = Layout { format, w: 1, h: 1, stride: raw.len() as u32 };
            assert_eq!(upright(&raw, l, false, Transform::Normal).unwrap().data[..3], [48, 100, 200], "{format:?}");
        }
        let l = Layout { format: Format::Rgb565, w: 1, h: 1, stride: 2 };
        assert_eq!(upright(&(25u16 << 11 | 25 << 5 | 6).to_le_bytes(), l, false, Transform::Normal).unwrap().data[..3], [49, 101, 206]);
        assert!(upright(&[0; 4], Layout { format: Format::Yuyv, ..l }, false, Transform::Normal).is_err());
    }

    #[test]
    fn an_upside_down_picture_is_put_right() {
        let l = Layout { format: Format::Xrgb8888, w: 1, h: 2, stride: 4 };
        assert_eq!(upright(&[1, 0, 0, 0, 2, 0, 0, 0], l, true, Transform::Normal).unwrap().data, [2, 0, 0, 0, 1, 0, 0, 0]);
    }
}
