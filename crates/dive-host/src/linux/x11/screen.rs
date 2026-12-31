//! Pictures of the screen through memory that the X server shares with us, and the news that something was drawn.

use std::{
    sync::{Arc, Mutex, OnceLock, PoisonError, atomic::{AtomicBool, AtomicU64, Ordering::{AcqRel, Acquire, Relaxed, Release}}},
    thread::{self, Thread}, time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use rustix::net::{AddressFamily, getsockname};
use x11rb::{
    NONE,
    connection::Connection,
    protocol::{Event, damage::{ConnectionExt as _, ReportLevel}, shm::{ConnectionExt as _, Seg}, xproto::{ConnectionExt as _, ImageFormat, Window}},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::super::memory::Memory;
use crate::Frame;

/// Has its own connection, so that a large picture never stands in front of a click.
pub struct Screen {
    x: RustConnection,
    root: Window,
    /// Colours of ten bits, as on some screens for work with pictures.
    fine: bool,
    display: Option<String>,
    shares: AtomicBool,
    memory: Mutex<Option<(Seg, Memory)>>,
    news: OnceLock<(Arc<News>, Option<Thread>)>,
}

impl Screen {
    pub fn new(display: Option<&str>) -> Result<Self> {
        let (x, screen) = x11rb::connect(display).context("no X11 screen found")?;
        let (root, fine) = (x.setup().roots[screen].root, x.setup().roots[screen].root_depth == 30);
        // Memory is handed over as a file. That works on this computer only, and trying it over a network would end the connection.
        let here = getsockname(x.stream()).is_ok_and(|a| a.address_family() == AddressFamily::UNIX);
        let shares = here && x.shm_query_version().ok().and_then(|c| c.reply().ok()).is_some_and(|v| (v.major_version, v.minor_version) >= (1, 2));
        Ok(Self { x, root, fine, display: display.map(Into::into), shares: shares.into(), memory: Mutex::new(None), news: OnceLock::new() })
    }

    pub fn capture(&self) -> Result<Frame> {
        let size = self.x.get_geometry(self.root)?.reply()?;
        let (w, h) = (size.width, size.height);
        let mut data = match self.shared(w, h) {
            Some(data) => data,
            None => self.x.get_image(ImageFormat::Z_PIXMAP, self.root, 0, 0, w, h, !0)?.reply()?.data,
        };
        ensure!(data.len() == w as usize * h as usize * 4, "this screen's colour depth is not supported");
        if self.fine {
            for p in data.as_chunks_mut::<4>().0 { let v = u32::from_le_bytes(*p); *p = (v >> 2 & 0xff | v >> 4 & 0xff00 | v >> 6 & 0xff0000).to_le_bytes(); }
        }
        Ok(Frame { w: w.into(), h: h.into(), data })
    }

    fn shared(&self, w: u16, h: u16) -> Option<Vec<u8>> {
        if !self.shares.load(Relaxed) { return None; }
        let size = w as usize * h as usize * 4;
        let mut memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        if memory.as_ref().is_none_or(|m| m.1.size != size) {
            if let Some(old) = memory.take() { let _ = self.x.shm_detach(old.0); }
            let new = share(&self.x, size);
            if new.is_err() { self.shares.store(false, Relaxed); }
            *memory = Some(new.ok()?);
        }
        let (segment, m) = memory.as_ref()?;
        let got = self.x.shm_get_image(self.root, 0, 0, w, h, !0, ImageFormat::Z_PIXMAP.into(), *segment, 0).ok()?.reply().ok()?;
        // SAFETY: the server writes to it only while it answers a request made under this lock.
        Some(unsafe { m.bytes() }[..size.min(got.size as usize)].to_vec())
    }

    /// Grows when something was drawn.
    pub fn changes(&self) -> u64 {
        let (news, ear) = self.news.get_or_init(|| {
            let news = Arc::new(News { drawn: 0.into(), read: true.into(), start: Instant::now(), told: u64::MAX.into() });
            let (ours, display) = (news.clone(), self.display.clone());
            let listen = move || {
                if let Err(e) = ours.listen(display.as_deref()) { eprintln!("the X server does not tell when it draws: {e}"); }
                ours.told.store(u64::MAX, Release);
            };
            (news, thread::Builder::new().name("news".into()).spawn(listen).ok().map(|t| t.thread().clone()))
        });
        let count = news.count();
        // Only after the count was taken, or what is drawn next would not be told.
        if !news.read.swap(true, AcqRel) && let Some(ear) = ear { ear.unpark(); }
        count
    }
}

fn share(x: &RustConnection, size: usize) -> Result<(Seg, Memory)> {
    let (memory, file) = Memory::new(size)?;
    let segment = x.generate_id()?;
    x.shm_attach_fd(segment, file, false)?.check()?;
    Ok((segment, memory))
}

/// Counts what is drawn. As long as the server does not tell, it counts time instead.
struct News { drawn: AtomicU64, /** Somebody has seen the present count. */ read: AtomicBool, start: Instant, /** When the server began to tell. */ told: AtomicU64 }

impl News {
    fn time(&self) -> u64 { self.start.elapsed().as_millis() as u64 / 8 }

    fn count(&self) -> u64 { self.drawn.load(Acquire) + self.time().min(self.told.load(Acquire)) }

    fn listen(self: &Arc<Self>, display: Option<&str>) -> Result<()> {
        let (x, screen) = x11rb::connect(display)?;
        let root = x.setup().roots[screen].root;
        x.damage_query_version(1, 1)?.reply()?;
        let damage = x.generate_id()?;
        // On the root window it covers everything on the screen. It reports once and is silent until it is emptied.
        x.damage_create(damage, root, ReportLevel::NON_EMPTY)?.check()?;
        self.told.store(self.time(), Release);
        while Arc::strong_count(self) > 1 {
            if !matches!(x.wait_for_event()?, Event::DamageNotify(_)) { continue; }
            // Count only when the server has emptied it. What is drawn before belongs to this count, what comes after is told again.
            x.damage_subtract(damage, NONE, NONE)?;
            x.sync()?;
            self.read.store(false, Release);
            self.drawn.fetch_add(1, Release);
            // A film draws all the time, and nobody looks more often than this. While nobody looks at all, the server is not even asked.
            thread::sleep(Duration::from_millis(8));
            while !self.read.load(Acquire) && Arc::strong_count(self) > 1 { thread::park_timeout(Duration::from_secs(1)); }
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    use std::{io::{BufRead, BufReader}, process::{Child, Command, Stdio}};

    use x11rb::protocol::xproto::{CreateGCAux, Rectangle};

    use super::*;

    /// A screen of its own, or nothing on a computer without Xvfb.
    pub struct Xvfb(Child, pub String);

    impl Xvfb {
        pub fn start(size: &str) -> Option<Self> {
            let child = Command::new("Xvfb").args(["-displayfd", "1", "-screen", "0", size, "-nolisten", "tcp"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            let Ok(mut child) = child else { println!("skipped, there is no Xvfb"); return None };
            let mut line = String::new();
            BufReader::new(child.stdout.take()?).read_line(&mut line).ok()?;
            Some(Self(child, format!(":{}", line.trim())))
        }
    }

    impl Drop for Xvfb { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }

    fn paint(x: &RustConnection, root: Window, colour: u32, r: Rectangle) {
        let gc = x.generate_id().unwrap();
        x.create_gc(gc, root, &CreateGCAux::new().foreground(colour)).unwrap();
        x.poly_fill_rectangle(root, gc, &[r]).unwrap();
        x.free_gc(gc).unwrap();
        x.sync().unwrap();
    }

    #[test]
    fn shared_memory_shows_the_same_as_the_slow_way() {
        let Some(server) = Xvfb::start("641x367x24") else { return };
        let screen = Screen::new(Some(&server.1)).unwrap();
        assert!(screen.shares.load(Relaxed));
        for i in 0..40i16 { paint(&screen.x, screen.root, (0x123456 * (i as u32 + 1)) & 0xffffff, Rectangle { x: i * 13, y: i * 7, width: 90, height: 60 }); }
        let fast = screen.capture().unwrap();
        assert!(screen.shares.load(Relaxed) && screen.memory.lock().unwrap().is_some());
        screen.shares.store(false, Relaxed);
        let slow = screen.capture().unwrap();
        assert_eq!((fast.w, fast.h), (641, 367));
        assert!(fast.data == slow.data && fast.data.iter().any(|b| *b > 0));
    }

    /// cargo test --release -p dive-host -- --ignored --nocapture how_long
    #[test]
    #[ignore = "it only prints times"]
    fn how_long_a_picture_takes() {
        for (w, h) in [(1280, 800), (1920, 1080)] {
            let Some(server) = Xvfb::start(&format!("{w}x{h}x24")) else { return };
            let screen = Screen::new(Some(&server.1)).unwrap();
            for (name, shares) in [("shared memory", true), ("through the connection", false)] {
                screen.shares.store(shares, Relaxed);
                let mut times: Vec<_> = (0..60).map(|_| { let start = Instant::now(); screen.capture().unwrap(); start.elapsed() }).collect();
                times.sort();
                println!("{w} x {h}, {name}: {:.2?} at best, {:.2?} in the middle", times[0], times[30]);
            }
        }
    }

    #[test]
    fn a_screen_without_colours_is_refused() {
        let Some(server) = Xvfb::start("320x200x8") else { return };
        let screen = Screen::new(Some(&server.1)).unwrap();
        assert!(screen.capture().is_err());
    }

    #[test]
    fn the_count_stands_still_until_something_is_drawn() {
        let Some(server) = Xvfb::start("640x480x24") else { return };
        let screen = Screen::new(Some(&server.1)).unwrap();
        screen.changes();
        thread::sleep(Duration::from_millis(400));
        let before = screen.changes();
        for _ in 0..10 { screen.capture().unwrap(); thread::sleep(Duration::from_millis(10)); }
        assert_eq!(screen.changes(), before, "taking pictures counts as drawing");
        for i in 0..3 {
            let before = screen.changes();
            paint(&screen.x, screen.root, 0xff0000 + i, Rectangle { x: 10, y: 10, width: 1, height: 1 });
            let start = Instant::now();
            while screen.changes() == before { assert!(start.elapsed() < Duration::from_secs(2), "drawing was not noticed"); thread::sleep(Duration::from_micros(200)); }
            println!("noticed after {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
            thread::sleep(Duration::from_millis(30));
        }
    }

    #[test]
    fn ten_bits_for_a_colour_become_eight() {
        let Some(server) = Xvfb::start("640x480x30") else { return };
        let screen = Screen::new(Some(&server.1)).unwrap();
        // Red, green and blue of 200, 100 and 50, four times as fine.
        paint(&screen.x, screen.root, 800 << 20 | 400 << 10 | 200, Rectangle { x: 0, y: 0, width: 100, height: 100 });
        for shares in [true, false] {
            screen.shares.store(shares, Relaxed);
            assert_eq!(screen.capture().unwrap().data[..3], [50, 100, 200]);
        }
    }

    #[test]
    fn nobody_listens_while_nobody_asks() {
        let Some(server) = Xvfb::start("640x480x24") else { return };
        let screen = Screen::new(Some(&server.1)).unwrap();
        screen.changes();
        thread::sleep(Duration::from_millis(300));
        let draw = |i| { paint(&screen.x, screen.root, i, Rectangle { x: 10, y: 10, width: 50, height: 50 }); thread::sleep(Duration::from_millis(20)); };
        let before = screen.changes();
        for i in 0..50 { draw(i); }
        let after = screen.changes();
        assert!((1..=2).contains(&(after - before)), "heard {} times of a film that nobody watches", after - before);
        // What came in the meantime is told now, and then everything as before.
        thread::sleep(Duration::from_millis(100));
        for i in 0..20 { let before = screen.changes(); draw(100 + i); assert!(screen.changes() > before); }
    }
}
