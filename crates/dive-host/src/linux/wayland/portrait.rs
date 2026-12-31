//! Finds a window on the screen by its own picture. Newer desktops, labwc from 0.20 on among them, draw a single window for whoever asks, without anything
//! that lies around it or above it. Where the same picture stands on the screen, there the window is, whatever its edges look like.

use std::{collections::HashMap, sync::Arc, time::Duration};

use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child, protocol::{wl_output::Transform, wl_shm::Format}};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
        ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1, ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};

use super::{screen::{Layout, Sheet, upright}, wire::{State, Wire}};
use crate::{Frame, Rect};

/// A window that is busy gets this long to be drawn.
const PATIENCE: Duration = Duration::from_millis(500);
/// So many points beside each other are compared at once.
const LONG: usize = 48;
/// With fewer changes of colour such a row could stand anywhere.
const LIVELY: usize = 6;

/// A window under the name that the newer protocols know it by.
pub struct Name { handle: ExtForeignToplevelHandleV1, title: String, app: String }

/// One picture that is being made.
pub struct Sitting {
    source: ExtImageCaptureSourceV1,
    session: ExtImageCopyCaptureSessionV1,
    frame: Option<ExtImageCopyCaptureFrameV1>,
    size: (u32, u32),
    format: Option<Format>,
    sheet: Option<Arc<Sheet>>,
    done: Option<bool>,
}

impl Drop for Sitting {
    fn drop(&mut self) {
        if let Some(f) = self.frame.take() { f.destroy(); }
        self.session.destroy();
        self.source.destroy();
    }
}

impl Sitting {
    /// The compositor has said what the memory has to look like.
    fn begin(&mut self, state: &super::wire::Tools, qh: &QueueHandle<State>) {
        let ((w, h), Some(format), None) = (self.size, self.format, &self.frame) else { return };
        let Ok(sheet) = Sheet::new(&state.shm, Layout { format, w, h, stride: w * 4 }, qh) else { self.done = Some(false); return };
        let frame = self.session.create_frame(qh, ());
        frame.attach_buffer(&sheet.buffer);
        frame.damage_buffer(0, 0, w as i32, h as i32);
        frame.capture();
        (self.frame, self.sheet) = (Some(frame), Some(Arc::new(sheet)));
    }
}

/// The picture of a window as it is now.
fn take(wire: &Wire, title: &str, app: &str) -> Option<Frame> {
    {
        let mut state = wire.state();
        let (sources, copies) = (state.tools.sources.clone()?, state.tools.copies.clone()?);
        let mut names = state.names.iter().filter(|n| n.title == title && n.app == app);
        // Of two windows with one name nobody can say which is which.
        let (Some(name), None) = (names.next(), names.next()) else { return None };
        let source = sources.create_source(&name.handle, &wire.qh, ());
        let session = copies.create_session(&source, Options::empty(), &wire.qh, ());
        state.sitting = Some(Sitting { source, session, frame: None, size: (0, 0), format: None, sheet: None, done: None });
    }
    wire.flush().ok()?;
    let done = wire.wait(PATIENCE, |s| s.sitting.as_ref().and_then(|t| t.done));
    let sitting = wire.state().sitting.take();
    let sheet = sitting.as_ref().and_then(|s| s.sheet.clone()).filter(|_| done == Some(true));
    drop(sitting);
    let _ = wire.flush();
    let sheet = sheet?;
    // SAFETY: the compositor has said that it is through with this memory.
    upright(unsafe { sheet.memory.bytes() }, sheet.layout, false, Transform::Normal).ok()
}

/// What is known by heart of a window: rows of points all over it that are easy to recognize, and where it was seen last.
pub struct Portrait { marks: Vec<Mark>, corner: (i32, i32) }

struct Mark { x: i32, y: i32, changes: usize, points: Vec<[u8; 3]> }

struct Points<'a> { all: &'a [[u8; 4]], w: i32, h: i32 }

impl<'a> Points<'a> {
    fn new(f: &'a Frame) -> Self { Self { all: f.data.as_chunks().0, w: f.w as i32, h: f.h as i32 } }

    fn row(&self, x: i32, y: i32) -> Option<&'a [[u8; 4]]> {
        if x < 0 || y < 0 || x + LONG as i32 > self.w || y >= self.h { return None; }
        let i = (y * self.w + x) as usize;
        self.all.get(i..i + LONG)
    }
}

impl Mark {
    fn is(&self, row: &[[u8; 4]]) -> bool { self.points.iter().zip(row).all(|(a, b)| *a == b[..3]) }
}

/// Where the window itself lies in its picture. Around it there can be a shadow, which comes out black here, and menus that reach beyond its edges.
fn inner(f: &Frame, (w, h): (i32, i32)) -> Option<Rect> {
    if (f.w as i32, f.h as i32) == (w, h) { return Some(Rect { x: 0, y: 0, w, h }); }
    let p = Points::new(f);
    if p.w < w || p.h < h { return None; }
    let lit = |x: i32, y: i32| p.all[(y * p.w + x) as usize][..3] != [0; 3];
    // Lines across the window that are exactly as long as it is tell where it begins. A menu makes a few of them longer, not most of them.
    let begin = |lines: i32, long: i32, size: i32, lit: &dyn Fn(i32, i32) -> bool| {
        let mut starts: HashMap<i32, i32> = HashMap::new();
        for line in 0..lines {
            let (Some(a), Some(b)) = ((0..long).find(|i| lit(*i, line)), (0..long).rfind(|i| lit(*i, line))) else { continue };
            if b - a + 1 == size { *starts.entry(a).or_default() += 1; }
        }
        starts.into_iter().max_by_key(|s| s.1).filter(|s| s.1 >= lines / 8).map(|s| s.0)
    };
    Some(Rect { x: begin(p.h, p.w, w, &lit)?, y: begin(p.w, p.h, h, &|y, x| lit(x, y))?, w, h })
}

/// The liveliest row in every part of the window, the liveliest of all first. One that looks like the row above or below it would not tell the height exactly.
fn marks(f: &Frame, part: Rect) -> Vec<Mark> {
    const PARTS: (i32, i32) = (8, 6);
    let p = Points::new(f);
    let mut best: HashMap<(i32, i32), (usize, i32, i32)> = HashMap::new();
    for y in 0..part.h {
        for x in (0..=part.w - LONG as i32).step_by(LONG / 2) {
            let Some(row) = p.row(part.x + x, part.y + y) else { continue };
            let changes = row.windows(2).filter(|w| w[0][..3] != w[1][..3]).count();
            let place = best.entry((x * PARTS.0 / part.w, y * PARTS.1 / part.h)).or_default();
            let like = |other| p.row(part.x + x, part.y + other).is_some_and(|o| o.iter().zip(row).all(|(a, b)| a[..3] == b[..3]));
            if changes >= LIVELY && changes > place.0 && !like(y - 1) && !like(y + 1) { *place = (changes, x, y); }
        }
    }
    let mut all: Vec<Mark> = best.into_values().filter(|b| b.0 > 0)
        .filter_map(|(changes, x, y)| Some(Mark { x, y, changes, points: p.row(part.x + x, part.y + y)?.iter().map(|c| [c[0], c[1], c[2]]).collect() })).collect();
    all.sort_by_key(|m| (std::cmp::Reverse(m.changes), m.y, m.x));
    all
}

impl Portrait {
    fn stands_at(&self, screen: &Points, (x, y): (i32, i32)) -> bool {
        let seen: Vec<bool> = self.marks.iter().filter_map(|m| screen.row(x + m.x, y + m.y).map(|r| m.is(r))).collect();
        let right = seen.iter().filter(|s| **s).count();
        // Something can lie above it, and a part can have changed since. But most of it has to be right, and more than one place.
        right >= 3.min(self.marks.len()) && right >= 2 && right * 5 >= seen.len() * 3
    }

    fn find(&mut self, screen: &Frame) -> Option<(i32, i32)> {
        let screen = Points::new(screen);
        for mark in self.marks.iter().take(8) {
            let mut places = Vec::new();
            let first = mark.points[0];
            for y in 0..screen.h {
                let row = &screen.all[(y * screen.w) as usize..((y + 1) * screen.w) as usize];
                for (x, _) in row.iter().enumerate().take((row.len() + 1).saturating_sub(LONG)).filter(|(_, p)| p[..3] == first) {
                    let corner = (x as i32 - mark.x, y - mark.y);
                    if mark.is(&row[x..x + LONG]) && self.stands_at(&screen, corner) { places.push(corner); }
                }
            }
            match places[..] { [] => {} [one] => { self.corner = one; return Some(one); } _ => return None }
        }
        None
    }

    /// Whether the window still stands where it was, and looks the same.
    pub fn still(&self, screen: &Frame) -> Option<(i32, i32)> { self.stands_at(&Points::new(screen), self.corner).then_some(self.corner) }
}

/// Asks for the picture of a window of this size and looks for it on the screen. Without a word when the desktop has no such pictures.
pub fn find(wire: &Wire, title: &str, app: &str, size: (i32, i32), screen: &Frame) -> Option<(Portrait, (i32, i32))> {
    let own = take(wire, title, app)?;
    let mut portrait = Portrait { marks: marks(&own, inner(&own, size)?), corner: (0, 0) };
    let corner = portrait.find(screen)?;
    Some((portrait, corner))
}

impl Dispatch<ExtForeignToplevelListV1, ()> for State {
    fn event(state: &mut Self, _: &ExtForeignToplevelListV1, event: ext_foreign_toplevel_list_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel: handle } = event { state.names.push(Name { handle, title: String::new(), app: String::new() }); }
    }

    event_created_child!(State, ExtForeignToplevelListV1, [ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ())]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for State {
    fn event(state: &mut Self, handle: &ExtForeignToplevelHandleV1, event: ext_foreign_toplevel_handle_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use ext_foreign_toplevel_handle_v1::Event;
        let Some(name) = state.names.iter_mut().find(|n| n.handle.id() == handle.id()) else { return };
        match event {
            Event::Title { title } => name.title = title,
            Event::AppId { app_id } => name.app = app_id,
            Event::Closed => { handle.destroy(); state.names.retain(|n| n.handle.id() != handle.id()); }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for State {
    fn event(state: &mut Self, session: &ExtImageCopyCaptureSessionV1, event: ext_image_copy_capture_session_v1::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        use ext_image_copy_capture_session_v1::Event;
        let tools = state.tools.clone();
        let Some(sitting) = state.sitting.as_mut().filter(|s| s.session.id() == session.id()) else { return };
        match event {
            Event::BufferSize { width, height } => sitting.size = (width, height),
            Event::ShmFormat { format: WEnum::Value(f @ (Format::Argb8888 | Format::Xrgb8888 | Format::Abgr8888 | Format::Xbgr8888)) } => sitting.format = Some(f),
            Event::Done => sitting.begin(&tools, qh),
            Event::Stopped => sitting.done = Some(false),
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for State {
    fn event(state: &mut Self, frame: &ExtImageCopyCaptureFrameV1, event: ext_image_copy_capture_frame_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let Some(sitting) = state.sitting.as_mut().filter(|s| s.frame.as_ref().is_some_and(|f| f.id() == frame.id())) else { return };
        match event {
            ext_image_copy_capture_frame_v1::Event::Ready => sitting.done = Some(true),
            ext_image_copy_capture_frame_v1::Event::Failed { .. } => sitting.done = Some(false),
            _ => {}
        }
    }
}

delegate_noop!(State: ignore ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(State: ignore ExtImageCaptureSourceV1);
delegate_noop!(State: ignore ExtImageCopyCaptureManagerV1);

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(w: u32, h: u32, colour: u32) -> Frame { Frame { w, h, data: colour.to_le_bytes().repeat((w * h) as usize) } }

    fn put(to: &mut Frame, from: &Frame, x: i32, y: i32) {
        for b in 0..from.h as i32 { for a in 0..from.w as i32 {
            let (tx, ty) = (x + a, y + b);
            if tx < 0 || ty < 0 || tx >= to.w as i32 || ty >= to.h as i32 { continue; }
            let (i, j) = ((ty * to.w as i32 + tx) as usize * 4, (b * from.w as i32 + a) as usize * 4);
            to.data[i..i + 4].copy_from_slice(&from.data[j..j + 4]);
        } }
    }

    /// Lines of something like letters on a white ground, each window with its own.
    fn window(w: u32, h: u32, seed: u32) -> Frame {
        let mut f = plain(w, h, 0xfafafa);
        for (i, p) in f.data.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            if y % 24 > 8 && y % 24 < 20 && x > 10 && x < w * 2 / 3 && ((x / 3).wrapping_mul(2_654_435_761) ^ (y / 2).wrapping_mul(seed * 40_503 + 7)).rotate_left(9) % 3 == 0 { p[..3].copy_from_slice(&[40, 30, 20]); }
        }
        f
    }

    fn portrait(f: &Frame, size: (i32, i32)) -> Portrait { Portrait { marks: marks(f, inner(f, size).unwrap()), corner: (0, 0) } }

    #[test]
    fn a_window_is_found_by_its_picture_and_a_moved_one_is_not_where_it_was() {
        let (front, back) = (window(300, 200, 1), window(400, 260, 2));
        let mut screen = plain(800, 480, 0x203040);
        put(&mut screen, &back, 60, 40);
        put(&mut screen, &front, 211, 97);
        let mut p = portrait(&front, (300, 200));
        assert_eq!(p.find(&screen), Some((211, 97)));
        assert_eq!(p.still(&screen), Some((211, 97)));
        let mut screen = plain(800, 480, 0x203040);
        put(&mut screen, &front, 211, 121);
        assert_eq!(p.still(&screen), None);
        assert_eq!(p.find(&screen), Some((211, 121)));
        // Half of it beyond the edge, and something above the rest.
        let mut screen = plain(800, 480, 0x203040);
        put(&mut screen, &front, -90, 300);
        put(&mut screen, &plain(40, 30, 0xff00ff), 20, 330);
        assert_eq!(p.find(&screen), Some((-90, 300)));
    }

    #[test]
    fn twins_and_empty_windows_are_nowhere() {
        let front = window(300, 200, 1);
        let mut screen = plain(800, 480, 0x203040);
        put(&mut screen, &front, 10, 40);
        put(&mut screen, &front, 400, 200);
        assert_eq!(portrait(&front, (300, 200)).find(&screen), None);
        let empty = plain(300, 200, 0xffffff);
        let mut screen = plain(800, 480, 0x203040);
        put(&mut screen, &empty, 10, 40);
        assert_eq!(portrait(&empty, (300, 200)).find(&screen), None);
    }

    #[test]
    fn a_shadow_and_a_menu_do_not_move_the_corner() {
        let front = window(300, 200, 3);
        // The picture that the desktop makes: black around the window, and a menu that hangs over the right edge.
        let mut own = plain(360, 250, 0);
        put(&mut own, &front, 22, 14);
        put(&mut own, &plain(80, 60, 0xe0e0e0), 280, 30);
        assert_eq!(inner(&own, (300, 200)), Some(Rect { x: 22, y: 14, w: 300, h: 200 }));
        let mut screen = plain(800, 480, 0x203040);
        put(&mut screen, &front, 150, 60);
        put(&mut screen, &plain(80, 60, 0xe0e0e0), 150 + 258, 60 + 16);
        assert_eq!(portrait(&own, (300, 200)).find(&screen), Some((150, 60)));
        assert_eq!(inner(&own, (310, 200)), None);
    }

    /// cargo test --release -p dive-host -- --ignored --nocapture how_long_the_search
    #[test]
    #[ignore = "it only prints times"]
    fn how_long_the_search_takes() {
        for (w, h) in [(800, 480), (1920, 1080)] {
            let front = window(w * 3 / 4, h * 3 / 4, 1);
            let mut screen = window(w, h, 5);
            put(&mut screen, &front, 31, 47);
            let t = std::time::Instant::now();
            let mut p = portrait(&front, (front.w as i32, front.h as i32));
            let learned = t.elapsed();
            assert_eq!(p.find(&screen), Some((31, 47)));
            let found = t.elapsed();
            assert!(p.still(&screen).is_some());
            println!("{w} x {h}: {learned:.1?} to learn it, {:.1?} to find it, {:.1?} to see it again", found - learned, t.elapsed() - found);
        }
    }
}
