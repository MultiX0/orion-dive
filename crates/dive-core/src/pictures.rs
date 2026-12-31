//! Hands the newest picture from the thread that unpacks it to the one that draws it, without copying and without waiting.

use std::sync::{Arc, Mutex};

use dive_video::Picture;

#[derive(Default)]
struct Slot { n: u32, picture: Picture, fresh: bool }

#[derive(Default)]
pub struct Pictures { middle: Mutex<Slot>, count: std::sync::atomic::AtomicU32 }

/// The side that unpacks.
pub struct Writer { shared: Arc<Pictures>, back: Picture }

/// The side that draws. There should be one.
pub struct Reader { shared: Arc<Pictures>, front: Slot }

impl Pictures {
    pub fn writer(self: &Arc<Self>) -> Writer { Writer { shared: self.clone(), back: Picture::default() } }
    pub fn reader(self: &Arc<Self>) -> Reader { Reader { shared: self.clone(), front: Slot::default() } }

    /// Takes the picture away when the device is closed.
    pub fn clear(&self) { *self.middle.lock().unwrap() = Slot { fresh: true, ..Slot::default() }; }
}

impl Writer {
    /// The memory for the next picture. Its old content is an earlier one.
    pub fn next(&mut self) -> &mut Picture { &mut self.back }

    pub fn done(&mut self) -> u32 {
        // Counts over the whole life of the program, so that a new connection never looks like an old picture.
        let n = self.shared.count.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_add(1).max(1);
        let mut m = self.shared.middle.lock().unwrap();
        std::mem::swap(&mut m.picture, &mut self.back);
        (m.n, m.fresh) = (n, true);
        n
    }
}

impl Reader {
    /// Number, width, height and pixels of the newest picture. Stays the same until the next call.
    pub fn newest(&mut self) -> Option<(u32, u32, u32, &[u8])> {
        let mut m = self.shared.middle.lock().unwrap();
        if m.fresh { std::mem::swap(&mut *m, &mut self.front); m.fresh = false; }
        drop(m);
        let p = &self.front.picture;
        (self.front.n > 0 && p.w > 0).then_some((self.front.n, p.w, p.h, p.rgba.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reader_sees_only_the_newest() {
        let shared = Arc::new(Pictures::default());
        let (mut w, mut r) = (shared.writer(), shared.reader());
        assert!(r.newest().is_none());
        let mut put = |v: u8| { *w.next() = Picture { w: 1, h: 1, rgba: vec![v; 4] }; w.done() };
        put(1);
        let n = put(2);
        assert_eq!(r.newest(), Some((n, 1, 1, &[2u8; 4][..])));
        assert_eq!(r.newest().unwrap().0, n);
        put(3);
        assert_eq!(r.newest().unwrap().3, [3; 4]);
        shared.clear();
        assert!(r.newest().is_none());
        put(4);
        assert_eq!(r.newest().unwrap().3, [4; 4]);
    }
}
