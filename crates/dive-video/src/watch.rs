//! The loop on the host. It looks when something changed, sends what the line can carry, and sharpens what has come to rest.

use std::{sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}}, thread::{self, Thread}, time::{Duration, Instant}};

use anyhow::{Context, Result};
use dive_host::Machine;
use tokio::sync::{mpsc::Permit, oneshot, watch};

use crate::{Blind, Encoded, Encoder, Live, Out, View, pace::Pace};

/// How often to look for news while something moves, and on a calm screen.
const QUICK: Duration = Duration::from_millis(8);
const CALM: Duration = Duration::from_millis(25);
/// Calm begins this long after the last movement.
const REST: Duration = Duration::from_secs(1);
/// Some graphics drivers draw without telling. A look now and then finds that out, and then the count is not trusted for a while.
const CHECK: Duration = Duration::from_secs(5);
const DOUBT: Duration = Duration::from_secs(30);
/// After a failure, for example while the screen changes its size, and after many in a row, as on a locked screen.
const PAUSE: Duration = Duration::from_millis(100);
const LONG_PAUSE: Duration = Duration::from_secs(1);
const MANY: u32 = 50;
/// So many failures in a row are more than a moment, and the controller hears of them.
const SOME: u32 = 10;
/// Requests for a full picture that come faster have to wait for what is on the way, or a window that is pulled larger fills a slow line.
const AGAIN: Duration = Duration::from_secs(1);

/// Watches the screen until nobody takes the pictures any more. Pauses while `view` is `None`. `got` is the number of the newest picture that
/// arrived at the controller. Sends nothing when nothing changed, and goes on when a screen that gave no pictures for a while comes back.
///
/// Every value that is sent to `view`, also the same one again, starts with a full picture. That is how a controller that lost one
/// asks for it. Pictures are numbered from 1, or go on from the last one of an earlier loop.
pub async fn watch_screen(machine: Arc<dyn Machine>, mut view: watch::Receiver<Option<View>>, mut got: watch::Receiver<u32>, out: Out) -> Result<()> {
    let (done, mut end) = oneshot::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (v, g, s, reader) = (view.clone(), got.clone(), stop.clone(), out.pictures.clone());
    // Capturing and compressing take milliseconds, again and again, so they get a thread of their own.
    let thread = thread::Builder::new().name("eyes".into()).spawn(move || { let _ = done.send(Eyes::new(machine, out, Instant::now).and_then(|e| e.run(v, g, &s))); })?;
    let eyes = Awake(thread.thread().clone(), stop);
    let (mut views, mut reports) = (true, true);
    loop {
        tokio::select! {
            r = &mut end => return r.context("watching the screen broke off")?,
            () = reader.closed() => return Ok(()),
            r = view.changed(), if views => views = r.is_ok(),
            r = got.changed(), if reports => reports = r.is_ok(),
        }
        eyes.0.unpark();
    }
}

/// Ends the thread when nobody waits for it any more.
struct Awake(Thread, Arc<AtomicBool>);

impl Drop for Awake { fn drop(&mut self) { self.1.store(true, Relaxed); self.0.unpark(); } }

struct Eyes {
    machine: Arc<dyn Machine>,
    out: Out,
    clock: fn() -> Instant,
    encoder: Encoder,
    pace: Pace,
    /// The number of the last picture.
    n: u32,
    /// The next picture has to do without earlier ones.
    full: bool,
    /// What the machine had counted when the last picture was taken.
    seen: Option<u64>,
    check: Instant,
    /// Until then the count is not trusted.
    doubt: Instant,
    /// The next picture is not taken earlier.
    next: Instant,
    /// Pictures in a row that showed nothing new.
    same: u32,
    moved: Instant,
    size: Option<(u32, u32)>,
    pointer: Option<(i32, i32)>,
    point: Instant,
    /// Until then a new beginning does not go ahead of what is on the way.
    again: Instant,
    failures: u32,
}

impl Eyes {
    fn new(machine: Arc<dyn Machine>, out: Out, clock: fn() -> Instant) -> Result<Self> {
        let now = clock();
        Ok(Self {
            n: out.last, machine, out, clock, encoder: Encoder::new()?, pace: Pace::new(now), full: true, seen: None, check: now, doubt: now, next: now,
            same: 0, moved: now, size: None, pointer: None, point: now, again: now, failures: 0,
        })
    }

    fn run(mut self, mut view: watch::Receiver<Option<View>>, mut got: watch::Receiver<u32>, stop: &AtomicBool) -> Result<()> {
        let mut wanted = *view.borrow_and_update();
        while !stop.load(Relaxed) {
            let now = (self.clock)();
            let new = { let v = view.borrow_and_update(); v.has_changed().then_some(*v) };
            if let Some(v) = new { (wanted, self.pointer) = (v, None); self.begin(now); }
            let Some(wanted) = wanted else { thread::park(); continue };
            self.pace.arrived(*got.borrow_and_update(), now);
            let rest = match self.step(wanted, now) {
                Ok(rest) => rest,
                Err(e) => {
                    // Whatever state this left behind, a new start does not depend on it.
                    self.encoder = Encoder::new()?;
                    self.begin(now);
                    self.failures = self.failures.saturating_add(1);
                    self.tell_blind(&e);
                    if self.failures < MANY { PAUSE } else { LONG_PAUSE }
                }
            };
            thread::park_timeout(rest);
        }
        Ok(())
    }

    /// A screen that changes its size gives no picture for a moment either, and that is no news.
    fn tell_blind(&self, e: &anyhow::Error) {
        let why = match e.downcast_ref() { Some(c) => Blind::Closed(*c), None if self.failures >= SOME => Blind::Broken, None => return };
        let news = Some((self.n, why));
        self.out.blind.send_if_modified(|old| std::mem::replace(old, news) != news);
    }

    fn begin(&mut self, now: Instant) {
        (self.full, self.moved, self.same) = (true, now, 0);
        if now >= self.again { (self.next, self.again) = (now, now + AGAIN); self.pace.forget(); }
    }

    /// Does what is due, and tells how long nothing else will be.
    fn step(&mut self, view: View, now: Instant) -> Result<Duration> {
        self.follow_pointer(now);
        let quick = if now - self.moved < REST { QUICK } else { CALM };
        if now < self.next { return Ok(quick.min(self.next - now)); }
        let out = self.out.pictures.clone();
        let count = self.machine.changes();
        let look = self.seen != Some(count) || self.full || now >= self.check || now < self.doubt;
        if look || self.encoder.waits() {
            // Too much is on the way. A picture taken now would be old when it can go.
            if !self.pace.open(self.encoder.least(self.full), view.fps) { return Ok(quick); }
            let Ok(place) = out.try_reserve() else { return Ok(quick) };
            if look { self.look(view, count, now)?; }
            if (self.full || self.encoder.waits()) && self.pace.open(self.encoder.least(self.full), view.fps) {
                let room = self.pace.room(self.encoder.points(), now);
                let picture = self.encoder.compress(room, self.full, now)?;
                self.full = false;
                self.send(place, picture);
                return Ok(quick);
            }
        }
        if self.pace.idle() && !self.encoder.waits() && self.encoder.rough(now) && let Ok(place) = out.try_reserve() {
            let picture = self.encoder.sharpen(self.pace.rest())?;
            self.send(place, picture);
        }
        Ok(quick)
    }

    fn look(&mut self, view: View, count: u64, now: Instant) -> Result<()> {
        let frame = self.machine.capture()?;
        let told = self.seen.replace(count) != Some(count);
        self.size = Some((frame.w, frame.h));
        if self.encoder.look(&frame, view, now)? {
            (self.same, self.moved) = (0, now);
            // The count may only be a moment behind.
            let behind = || { thread::sleep(Duration::from_millis(10)); self.machine.changes() != count };
            if !told && !self.full && (now < self.doubt || !behind()) { self.doubt = now + DOUBT; }
        } else { self.same = self.same.saturating_add(1); }
        // Where the machine cannot tell, a screen that stays the same is looked at less and less often.
        let gap = Duration::from_secs(1) / view.fps.clamp(1, 60) as u32 * (1 + self.same / 15).min(3);
        // One picture may come a little sooner after a late one. So a film is seen as it is drawn, and not up to a whole gap later.
        (self.next, self.check) = (self.next.max(now.checked_sub(gap / 2).unwrap_or(now)) + gap, now + CHECK);
        Ok(())
    }

    fn send(&mut self, place: Permit<Live>, encoded: Encoded) {
        (self.n, self.failures) = (self.n + 1, 0);
        self.pace.sent(self.n, encoded.data.len(), (self.clock)());
        place.send(Live { n: self.n, encoded });
        self.out.blind.send_if_modified(|old| old.take().is_some());
    }

    fn follow_pointer(&mut self, now: Instant) {
        let Some((w, h)) = self.size.filter(|_| now >= self.point) else { return };
        self.point = now + Duration::from_millis(16);
        let Ok((x, y)) = self.machine.pointer() else { return };
        if self.pointer == Some((x, y)) { return; }
        let part = |v: i32, all: u32| ((v as f32 + 0.5) / all as f32).clamp(0.0, 1.0);
        self.out.pointer.send_replace((part(x, w), part(y, h)));
        (self.pointer, self.moved, self.same) = (Some((x, y)), now, 0);
    }
}

/// The loop, the encoder and the decoder are the real ones. Only the line and the time are played, so a busy computer changes nothing.
#[cfg(test)]
mod tests {
    use std::{cell::Cell, collections::VecDeque};

    use dive_host::Frame;

    use super::*;
    use crate::{Decoder, Picture, common::{Dice, Stage, compare, desk, fill, write}};

    thread_local! { static TIME: Cell<Option<Instant>> = const { Cell::new(None) }; }

    const VIEW: View = View { w: 1280, h: 720, fps: 30 };

    /// The round trip in seconds, and from which second on the line carries how many bytes per second.
    struct Line { trip: f64, speed: &'static [(f64, f64)] }

    impl Line {
        /// When the last byte is through of what begins to pass at `from`.
        fn pass(&self, mut from: f64, mut bytes: f64) -> f64 {
            for (i, (_, speed)) in self.speed.iter().enumerate() {
                let end = self.speed.get(i + 1).map_or(f64::MAX, |s| s.0);
                if from >= end { continue; }
                if from + bytes / speed <= end { return from + bytes / speed; }
                (bytes, from) = (bytes - (end - from) * speed, end);
            }
            unreachable!()
        }
    }

    /// Eight squares, black or white, tell which change a picture shows.
    fn number(f: &mut Frame, n: u8) { for i in 0..8 { fill(f, 16 * i, 0, 16, 16, if n >> i & 1 == 1 { [255; 3] } else { [0; 3] }); } }
    fn read(p: &Picture) -> u8 { (0..8).map(|i| ((p.rgba[(8 * p.w as usize + 16 * i + 8) * 4] > 127) as u8) << i).sum() }

    /// A picture at the other end: when it was sent and came, its bytes, and the newest change in it.
    struct Seen { sent: f64, came: f64, bytes: usize, newest: usize }

    struct Told { pictures: f64, bytes: f64, middle: f64, late: f64 }

    struct Play { gap: f64, seen: Vec<Seen>, screen: Frame, picture: Picture }

    /// Draws a change every `gap` seconds.
    fn play(line: Line, gap: f64, secs: f64, change: impl Fn(&mut Frame, u32)) -> Play {
        let zero = Instant::now();
        let at = |t: f64| zero + Duration::from_secs_f64(t);
        TIME.set(Some(zero));
        let stage = Arc::new(Stage::new(desk(VIEW.w, VIEW.h, 6), true));
        let (o, mut out) = crate::channel(4, 0);
        let mut eyes = Eyes::new(stage.clone(), o, || TIME.get().unwrap()).unwrap();
        let (mut decoder, mut picture, mut seen) = (Decoder::new().unwrap(), Picture::default(), Vec::<Seen>::new());
        let (mut reports, mut free, mut wake, mut drawn) = (VecDeque::new(), 0.0f64, 0.0, 0);
        for ms in 0..(secs * 1e3) as u32 {
            let t = ms as f64 / 1e3;
            TIME.set(Some(at(t)));
            if t >= drawn as f64 * gap { stage.draw(|f| { change(f, drawn); number(f, drawn as u8); }); drawn += 1; }
            while reports.front().is_some_and(|r: &(f64, u32)| r.0 <= t) { eyes.pace.arrived(reports.pop_front().unwrap().1, at(t)); wake = t; }
            if t < wake { continue; }
            wake = t + eyes.step(VIEW, at(t)).unwrap().as_secs_f64();
            while let Ok(live) = out.pictures.try_recv() {
                let Live { n, encoded } = live;
                free = line.pass(free.max(t), encoded.data.len() as f64);
                let came = free + line.trip / 2.0;
                reports.push_back((came + line.trip / 2.0, n));
                assert!(decoder.decode(&encoded.data, &mut picture).unwrap());
                let newest = (0..drawn as usize).rev().find(|i| *i as u8 == read(&picture)).expect("the number cannot be read");
                seen.push(Seen { sent: t, came, bytes: encoded.data.len(), newest });
            }
        }
        let screen = stage.screen.lock().unwrap().clone();
        Play { gap, seen, screen, picture }
    }

    impl Play {
        /// How long the changes between two moments took until they were seen, and what came in that time.
        fn told(&self, name: &str, from: f64, to: f64) -> Told {
            let mut late: Vec<f64> = (0..).map(|i| (i, i as f64 * self.gap)).skip_while(|c| c.1 < from).take_while(|c| c.1 < to)
                .filter_map(|(i, t)| self.seen.iter().find(|s| s.newest >= i).map(|s| (s.came - t) * 1e3)).collect();
            late.sort_by(f64::total_cmp);
            let part: Vec<_> = self.seen.iter().filter(|s| (from..to).contains(&s.sent)).collect();
            let at = |p: f64| late[((late.len() - 1) as f64 * p) as usize];
            let told = Told { pictures: part.len() as f64 / (to - from), bytes: part.iter().map(|s| s.bytes as f64).sum::<f64>() / (to - from), middle: at(0.5), late: at(0.95) };
            println!("{name}: {:.1} pictures and {:.0} KB a second, a change is seen after {:.0} ms, {:.0} for 95 of 100, {:.0} at most",
                told.pictures, told.bytes / 1e3, told.middle, told.late, at(1.0));
            told
        }

        fn large(&self) -> Vec<(f64, usize)> { self.seen.iter().filter(|s| s.bytes > 8000).map(|s| (s.sent, s.bytes / 1000)).collect() }
    }

    /// A letter, and after every twenty of them a new window full of text.
    fn work(f: &mut Frame, i: u32) {
        let mut dice = Dice(i + 1);
        write(f, 60 + i % 90 * 8, 500 + i / 90 * 17, 16, 14, [250; 3], &mut dice);
        if i % 20 == 19 { fill(f, 700, 40, 520, 400, [250; 3]); write(f, 706, 60, 508, 370, [40; 3], &mut dice); }
    }

    /// Clouds with grain in a quarter of the screen.
    fn film() -> impl Fn(&mut Frame, u32) {
        let mut dice = Dice(8);
        let scenes: Vec<Vec<u8>> = (0..40).map(|i| (0..320 * 180).flat_map(|p| {
            let (a, b, t, grain) = ((p % 320) as f32 / 45.0, (p / 320) as f32 / 35.0, i as f32 / 12.0, dice.roll(12) as f32);
            let v = (a + t).sin() + (b * 1.7 - t * 1.3).cos() + (a * 2.3 + b + t * 2.1).sin();
            [90.0 + 25.0 * (b - v).cos(), 120.0 + 30.0 * (v + a).sin(), 128.0 + 40.0 * v, 0.0].map(|c| (c + grain) as u8)
        }).collect()).collect();
        move |f, i| for y in 0..360 {
            let from = &scenes[i as usize % scenes.len()][y / 2 * 320 * 4..];
            let to = &mut f.data[((300 + y) * 1280 + 600) * 4..][..640 * 4];
            for (to, from) in to.as_chunks_mut::<8>().0.iter_mut().zip(from.as_chunks::<4>().0) { to[..4].copy_from_slice(from); to[4..].copy_from_slice(from); }
        }
    }

    #[test]
    fn work_over_good_and_bad_lines() {
        for (name, trip, speed, middle, late) in [
            ("40 Mbit/s, 20 ms", 0.02, 5e6, 25.0, 50.0), ("8 Mbit/s, 40 ms", 0.04, 1e6, 40.0, 150.0), ("1 Mbit/s, 120 ms", 0.12, 125e3, 130.0, 500.0),
        ] {
            let p = play(Line { trip, speed: Box::leak(Box::new([(0.0, speed)])) }, 0.15, 14.0, work);
            p.told(&format!("work, {name}, at the beginning"), 0.0, 2.0);
            let t = p.told(&format!("work, {name}, then"), 2.0, 13.0);
            println!("  large pictures (second, KB): {:?}; at the end {}", p.large(), compare(&p.screen, &p.picture));
            assert!(t.middle < middle && t.late < late && t.pictures > 6.0);
        }
    }

    #[test]
    fn a_film_over_good_and_bad_lines() {
        for (name, trip, speed) in [("40 Mbit/s, 20 ms", 0.02, 5e6), ("8 Mbit/s, 40 ms", 0.04, 1e6), ("1 Mbit/s, 120 ms", 0.12, 125e3)] {
            let p = play(Line { trip, speed: Box::leak(Box::new([(0.0, speed)])) }, 1.0 / 30.0, 9.0, film());
            let t = p.told(&format!("film, {name}"), 2.0, 8.5);
            let sizes: Vec<_> = p.seen.iter().skip(p.seen.len() - 12).map(|s| s.bytes / 1000).collect();
            println!("  the last pictures: {sizes:?} KB; at the end {}", compare(&p.screen, &p.picture));
            assert!(t.pictures > 25.0 && t.late < 1e3 * trip + 100.0 && t.bytes < speed * 1.05);
        }
    }

    #[test]
    fn a_line_that_breaks_down_comes_back() {
        let p = play(Line { trip: 0.04, speed: &[(0.0, 1e6), (4.0, 1e3), (8.0, 1e6)] }, 1.0 / 30.0, 13.0, film());
        p.told("film, 8 Mbit/s", 1.0, 3.9);
        p.told("only 8 kbit/s are left", 4.0, 7.9);
        p.told("half a second after", 8.0, 8.5);
        let t = p.told("then", 8.5, 12.5);
        assert!(t.pictures > 25.0 && t.late < 100.0);
    }

    /// Changes, sizes, failures, lost reports and requests for full pictures in any order. In the end the picture is sharp and it is silent.
    #[test]
    fn whatever_happens_the_last_state_arrives_sharp() {
        for seed in 1..29 {
            let mut dice = Dice(seed * 7919);
            for _ in 0..5 { dice.roll(9); }
            let line = Line { trip: [0.01, 0.05, 0.2][dice.roll(3) as usize], speed: Box::leak(Box::new([(0.0, [5e6, 1e6, 125e3, 30e3][dice.roll(4) as usize])])) };
            let zero = Instant::now();
            let at = |t: f64| zero + Duration::from_secs_f64(t);
            TIME.set(Some(zero));
            let (mut size, mut view) = ((640, 400), View { w: 640, h: 400, fps: 30 });
            let stage = Arc::new(Stage::new(desk(size.0, size.1, 6), true));
            let (o, mut out) = crate::channel(2, 0);
            let mut eyes = Eyes::new(stage.clone(), o, || TIME.get().unwrap()).unwrap();
            let (mut decoder, mut picture, mut reports, mut free, mut wake, mut deaf, mut last) = (Decoder::new().unwrap(), Picture::default(), VecDeque::new(), 0.0f64, 0.0, 0.0, 0.0);
            let (busy, mut story) = (6.0, Vec::new());
            for ms in 0..40_000 {
                let t = ms as f64 / 1e3;
                TIME.set(Some(at(t)));
                if t < busy && dice.roll(120) == 0 {
                    let (x, y, what) = (dice.roll(600), dice.roll(390), dice.roll(9));
                    story.push((ms, what));
                    match what {
                        0..=2 => stage.draw(|f| { fill(f, x, y, 30, 9, [200, 30, 9]); write(f, x, y, 60, 40, [10, 90, 200], &mut dice) }),
                        3 => stage.draw(|f| { let row = f.w as usize * 4; f.data.copy_within(row * 17.., 0) }),
                        4 => stage.draw(|f| for b in &mut f.data { *b = dice.roll(256) as u8; }),
                        5 => { view = [View { w: 640, h: 400, fps: 30 }, View { w: 500, h: 900, fps: 60 }, view][dice.roll(3) as usize]; eyes.begin(at(t)); wake = t; }
                        6 => { size = [(640, 400), (720, 450), (333, 517)][dice.roll(3) as usize]; let new = desk(size.0, size.1, seed); stage.draw(|f| *f = new) }
                        7 => { let b = stage.broken.load(std::sync::atomic::Ordering::SeqCst); stage.broken.store(!b, std::sync::atomic::Ordering::SeqCst) }
                        _ => deaf = t + 1.0,
                    }
                }
                if t >= busy { stage.broken.store(false, std::sync::atomic::Ordering::SeqCst); }
                while reports.front().is_some_and(|r: &(f64, u32)| r.0 <= t && t >= deaf) { eyes.pace.arrived(reports.pop_front().unwrap().1, at(t)); wake = t; }
                if t < wake { continue; }
                wake = t + match eyes.step(view, at(t)) { Ok(rest) => rest.as_secs_f64(), Err(_) => { eyes.encoder = Encoder::new().unwrap(); eyes.begin(at(t)); 0.1 } };
                while let Ok(live) = out.pictures.try_recv() {
                    let Live { n, encoded } = live;
                    free = line.pass(free.max(t), encoded.data.len() as f64);
                    reports.push_back((free + line.trip, n));
                    assert!(decoder.decode(&encoded.data, &mut picture).unwrap());
                    last = t;
                }
            }
            // As good as for somebody who comes only now, in every block.
            let (mut fresh, screen) = (Picture::default(), stage.screen.lock().unwrap().clone());
            Decoder::new().unwrap().decode(&Encoder::new().unwrap().encode(&screen, view, 60_000_000, true).unwrap().data, &mut fresh).unwrap();
            assert_eq!((picture.w, picture.h), (fresh.w, fresh.h));
            let mut blocks = vec![0u32; (picture.w.div_ceil(16) * picture.h.div_ceil(16)) as usize];
            for (i, (p, q)) in picture.rgba.as_chunks::<4>().0.iter().zip(fresh.rgba.as_chunks::<4>().0).enumerate() {
                let (x, y) = (i as u32 % picture.w, i as u32 / picture.w);
                blocks[(y / 16 * picture.w.div_ceil(16) + x / 16) as usize] += (p[1].abs_diff(q[1]) as u32).pow(2);
            }
            let worst = *blocks.iter().max().unwrap() / 256;
            println!("seed {seed}: {} bytes a second, round trip {}, silent after {last:.1}, {} x {}, the worst block is off by {worst}", line.speed[0].1, line.trip, picture.w, picture.h);
            assert!(last < 30.0, "it is never silent");
            assert!(worst < 45, "{story:?}");
        }
    }

    /// Somebody pulls at the window, and each new size asks for a full picture.
    #[test]
    fn a_view_that_changes_all_the_time_does_not_fill_the_line() {
        let line = Line { trip: 0.1, speed: &[(0.0, 125e3)] };
        let zero = Instant::now();
        let at = |t: f64| zero + Duration::from_secs_f64(t);
        TIME.set(Some(zero));
        let stage = Arc::new(Stage::new(desk(VIEW.w, VIEW.h, 6), true));
        let (o, mut out) = crate::channel(2, 0);
        let mut eyes = Eyes::new(stage.clone(), o, || TIME.get().unwrap()).unwrap();
        let (mut view, mut free, mut reports, mut came, mut bytes, mut pictures) = (VIEW, 0.0f64, VecDeque::new(), 0.0, 0, 0);
        for ms in 0..12_000 {
            let t = ms as f64 / 1e3;
            TIME.set(Some(at(t)));
            if (2000..4000).contains(&ms) && ms % 33 == 0 { view.w -= 6; eyes.begin(at(t)); }
            while reports.front().is_some_and(|r: &(f64, u32)| r.0 <= t) { eyes.pace.arrived(reports.pop_front().unwrap().1, at(t)); }
            eyes.step(view, at(t)).unwrap();
            while let Ok(live) = out.pictures.try_recv() {
                let Live { n, encoded } = live;
                free = line.pass(free.max(t), encoded.data.len() as f64);
                reports.push_back((free + line.trip, n));
                if (2000..4000).contains(&ms) { bytes += encoded.data.len(); pictures += 1; }
                if came == 0.0 && encoded.w as u32 == view.w && ms >= 3990 - 33 { came = free + line.trip / 2.0; }
            }
        }
        println!("{pictures} pictures with {} KB in two seconds, the last size is there at {came:.2}", bytes / 1000);
        assert!(came < 5.0);
    }
}
