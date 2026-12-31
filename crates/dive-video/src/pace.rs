//! How much may be sent, and when. The controller reports the newest picture that arrived. From that alone the pace guesses how fast
//! the line is and how long its way, and keeps what is on the way small. The time comes from outside, so a test can play any line.

use std::{collections::VecDeque, time::{Duration, Instant}};

/// Bytes per second: the first guess for a line, and what the guess is kept between.
const START: f64 = 750e3;
const SLOWEST: f64 = 8e3;
const FASTEST: f64 = 4e6;
/// Seconds that a picture may spend waiting and passing the narrowest part of the line, beyond the way itself.
const QUEUE: f64 = 0.1;
/// Seconds between two pictures of a film when the line is the limit. Fewer but better ones look calmer than many poor ones.
const BEAT: f64 = 0.05;
/// Bytes per second and point for a film that runs on and on, about 4 Mbit/s at 1280x720.
const FILM: f64 = 0.4;
/// The round trip of a line that has not been measured.
const TRIP: f64 = 0.05;
/// The shortest round trip is taken from this much time and as much before.
const MEMORY: Duration = Duration::from_secs(3);
/// The speed is taken from this much time of a busy line.
const SPAN: Duration = Duration::from_millis(500);

struct Sent {
    n: u32,
    at: Instant,
    bytes: f64,
    /// It found an empty line.
    alone: bool,
    /// It would have been better with more room.
    tight: bool,
}

/// A round trip on an empty line in seconds, and the bytes that made it.
#[derive(Clone, Copy)]
struct Trip { secs: f64, bytes: f64 }

pub struct Pace {
    /// The guess for the line in bytes per second, and what it cannot be more than by the last report.
    pub rate: f64,
    most: f64,
    way: VecDeque<Sent>,
    /// What came through while the line had no rest: when, and how many bytes. The first entry only marks the beginning.
    busy: VecDeque<(Instant, f64)>,
    /// The shortest round trip in the present stretch of time and in the one before.
    trips: [Option<Trip>; 2],
    turn: Instant,
    /// Bytes saved up. A single change may use them at once, a film has to live on what flows in.
    purse: f64,
    filled: Instant,
    offer: f64,
}

impl Pace {
    pub fn new(now: Instant) -> Self {
        Self { rate: START, most: f64::MAX, way: VecDeque::new(), busy: VecDeque::new(), trips: [None; 2], turn: now, purse: f64::MAX, filled: now, offer: 0.0 }
    }

    /// Nothing is on the way.
    pub fn idle(&self) -> bool { self.way.is_empty() }

    pub fn sent(&mut self, n: u32, bytes: usize, now: Instant) {
        let bytes = bytes as f64;
        self.purse -= bytes;
        self.way.push_back(Sent { n, at: now, bytes, alone: self.way.is_empty(), tight: bytes > self.offer * 0.7 });
    }

    /// The controller has everything up to `n`.
    pub fn arrived(&mut self, n: u32, now: Instant) {
        if self.way.back().is_none_or(|s| n > s.n) || self.way.front().is_none_or(|s| n < s.n) { return; }
        let done: Vec<Sent> = self.way.drain(..self.way.partition_point(|s| s.n <= n)).collect();
        let (first, bytes) = (&done[0], done.iter().map(|s| s.bytes).sum::<f64>());

        let (best, after) = (self.shortest(), |secs: f64| first.at + Duration::from_secs_f64(secs));
        if self.busy.back().is_some_and(|(last, _)| after(self.trip()) <= *last) {
            // It was in the line behind the one before.
            self.busy.push_back((now, bytes));
            while self.busy[1].0 + SPAN < now { self.busy.pop_front(); }
        } else {
            // It had the line for itself. The shortest trip says when how much of it could be here, the rest passed after that.
            let Trip { secs, bytes: free } = best.unwrap_or(Trip { secs: TRIP, bytes: 0.0 });
            self.busy = VecDeque::from([(after(secs).min(now), 0.0), (now, (bytes - free).max(0.0))]);
        }
        self.learn(self.busy.iter().skip(1).map(|b| b.1).sum(), (now - self.busy[0].0).as_secs_f64(), best.is_some());
        // Nothing would ever contradict a guess that is too low, so it tries a little more where more is wanted.
        if done.iter().any(|s| s.tight) { self.rate = (self.rate * 1.1).min(self.most).min(FASTEST); }

        let last = &done[done.len() - 1];
        let trip = Trip { secs: (now - last.at).as_secs_f64(), bytes: last.bytes };
        // Others waited behind earlier ones. They count only if they came sooner than the way should allow.
        if !last.alone && trip.secs >= self.trip() { return; }
        if last.alone && now - self.turn > MEMORY { (self.trips, self.turn) = ([None, self.trips[0].or(self.trips[1])], now); }
        if self.trips[0].is_none_or(|t| trip.secs < t.secs) { self.trips[0] = Some(trip); }
        // A shorter trip than ever puts the one that was the shortest into another light.
        if let Some(old) = best.filter(|t| t.secs > trip.secs && t.bytes > trip.bytes) { self.learn(old.bytes - trip.bytes, old.secs - trip.secs, true); }
    }

    /// `bytes` passed the line in `took` seconds. A single strange report moves a known line only so far.
    fn learn(&mut self, bytes: f64, took: f64, known: bool) {
        // Whatever holds pictures up makes the time longer, never shorter. So the line is at least this fast,
        let least = (bytes / (took + 0.01)).min(self.rate * 2.0);
        self.rate = self.rate.max(least);
        // and at most this fast. A few bytes say nothing: their time is that of a hold-up, not theirs.
        self.most = if bytes > (self.rate * 0.015).min(10e3) { bytes / (took - 0.03).max(0.001) } else { f64::MAX };
        self.rate = self.rate.min(if known { self.most.max(self.rate / 4.0) } else { self.most });
        self.rate = self.rate.clamp(SLOWEST, FASTEST);
    }

    fn shortest(&self) -> Option<Trip> { self.trips.into_iter().flatten().min_by(|a, b| a.secs.total_cmp(&b.secs)) }

    /// The way alone, without the time that the bytes need. Unknown while the bytes took most of it.
    fn trip(&self) -> f64 {
        let Some(Trip { secs, bytes }) = self.shortest() else { return TRIP };
        let passing = bytes / self.rate;
        if passing < secs / 2.0 { secs - passing } else { TRIP.min(secs) }
    }

    /// What may still be sent before too much is on the way.
    fn left(&self) -> f64 { self.rate * (self.trip() + QUEUE) - self.way.iter().map(|s| s.bytes).sum::<f64>() }

    /// Whether a picture of at least `least` bytes may be sent now. On an empty line always.
    pub fn open(&self, least: usize, fps: u8) -> bool {
        self.idle() || ((self.way.len() as f64) < 2.0 + self.trip() * fps as f64 && least as f64 <= self.left())
    }

    /// The bytes that the next picture may take, if it may be sent. `points` is its size.
    pub fn room(&mut self, points: usize, now: Instant) -> usize {
        let flow = self.rate.min(points as f64 * FILM);
        // Slower than the line, or a film that waits for the line would seem to save.
        self.purse = (self.purse + flow * 0.7 * (now - self.filled).as_secs_f64()).clamp(0.0, flow * 0.5);
        self.filled = now;
        let share = (self.purse / 2.0).max(flow * BEAT).min(self.rate * QUEUE);
        let left = if self.idle() { f64::MAX } else { self.left().max(0.0) };
        // A film that has its fill does not ask for a faster line.
        let filled = share == flow * BEAT && flow < self.rate && share <= left;
        self.offer = if filled { f64::MAX } else { share.min(left) };
        share.min(left) as usize
    }

    /// The bytes for a picture that nobody waits for. Somebody may type while it is on its way, and his letter comes behind it.
    pub fn rest(&self) -> usize { (self.rate * 0.2) as usize }

    /// What is on the way does not count any more.
    pub fn forget(&mut self) { self.way.clear(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line: everything passes one after the other through a narrow part whose speed changes with time. A report can be late.
    struct Line { speed: fn(f64) -> f64, trip: fn(f64) -> f64, late: fn(u32) -> f64 }

    fn never(_: u32) -> f64 { 0.0 }

    /// What is on the screen: the bytes of the best and of the coarsest picture of a change at a time, or nothing new.
    type Show = fn(u64) -> Option<(usize, usize)>;

    fn film(_: u64) -> Option<(usize, usize)> { Some((20_000, 1500)) }

    /// A letter every 150 ms, and a new window every three seconds.
    fn work(ms: u64) -> Option<(usize, usize)> { if ms % 3000 == 1000 { Some((90_000, 22_000)) } else if ms % 150 == 0 { Some((300, 60)) } else { None } }

    struct Seen { changed: f64, sent: f64, there: f64, bytes: usize, best: usize }

    /// Plays some seconds the way `watch_screen` does and returns the pictures.
    fn play(line: Line, show: Show, secs: u64) -> Vec<Seen> {
        let zero = Instant::now();
        let at = |t: f64| zero + Duration::from_secs_f64(t);
        let mut pace = Pace::new(zero);
        let (mut seen, mut reports, mut waiting) = (Vec::<Seen>::new(), VecDeque::<(f64, u32)>::new(), None::<((usize, usize), f64)>);
        let (mut free, mut next) = (0.0f64, 0.0);
        for ms in 0..secs * 1000 {
            let t = ms as f64 / 1000.0;
            while reports.front().is_some_and(|r| r.0 <= t) { pace.arrived(reports.pop_front().unwrap().1, at(t)); }
            if let Some(new) = show(ms) {
                // A film moves on while it waits, so only its newest picture counts. Other changes add up.
                let since = waiting.filter(|w| w.0.0 > new.0);
                waiting = Some(since.unwrap_or((new, t)));
            }
            let Some(((best, least), changed)) = waiting else { continue };
            if t < next { continue; }
            if !pace.open(least, 30) { continue; }
            let bytes = pace.room(1280 * 720, at(t)).clamp(least, best);
            pace.sent(seen.len() as u32 + 1, bytes, at(t));
            let mut left = bytes as f64;
            free = free.max(t);
            while left > 0.0 { left -= (line.speed)(free) * 0.0005; free += 0.0005; }
            let there = free + (line.trip)(t) / 2.0;
            seen.push(Seen { changed, sent: t, there, bytes, best });
            let n = seen.len() as u32;
            let told = there + (line.trip)(t) / 2.0 + (line.late)(n);
            reports.push_back((reports.back().map_or(told, |r| r.0.max(told)), n));
            (waiting, next) = (None, t + 0.033);
        }
        seen
    }

    struct Told { rate: f64, bytes: f64, middle: f64, most: f64 }

    /// Prints and returns what the controller saw of the pictures sent between two moments.
    fn told(name: &str, seen: &[Seen], from: f64, to: f64) -> Told {
        let part: Vec<&Seen> = seen.iter().filter(|s| (from..to).contains(&s.sent)).collect();
        let mut late: Vec<f64> = part.iter().map(|s| (s.there - s.changed) * 1e3).collect();
        late.sort_by(f64::total_cmp);
        let at = |p: f64| late.get((late.len().max(1) as f64 * p) as usize).copied().unwrap_or(0.0);
        let told = Told { rate: part.len() as f64 / (to - from), bytes: part.iter().map(|s| s.bytes as f64).sum::<f64>() / (to - from), middle: at(0.5), most: at(0.95) };
        println!("{name}: {:.1} pictures a second, {:.0} KB/s, delay {:.0} ms in the middle, {:.0} for 95 of 100, {:.0} at most",
            told.rate, told.bytes / 1e3, told.middle, told.most, late.last().copied().unwrap_or(0.0));
        told
    }

    #[test]
    fn a_good_line_gets_every_picture_at_its_best() {
        let seen = play(Line { speed: |_| 5e6, trip: |_| 0.02, late: never }, film, 12);
        let p = told("40 Mbit/s, 20 ms, film", &seen, 1.0, 12.0);
        assert!(p.rate > 29.0 && p.bytes > 350e3 && p.most < 20.0);
        let seen = play(Line { speed: |_| 5e6, trip: |_| 0.02, late: never }, work, 30);
        let p = told("40 Mbit/s, 20 ms, work", &seen, 0.0, 30.0);
        assert!(p.most < 40.0 && seen.iter().skip(20).all(|s| s.bytes as f64 > s.best as f64 * 0.8));
    }

    #[test]
    fn one_megabit_keeps_the_picture_fresh() {
        let line = || Line { speed: |_| 125e3, trip: |_| 0.12, late: never };
        let p = told("1 Mbit/s, 120 ms, film", &play(line(), film, 22), 2.0, 22.0);
        assert!(p.rate > 18.0 && p.bytes > 110e3 && p.most < 200.0);
        let seen = play(line(), work, 32);
        told("1 Mbit/s, 120 ms, the start of the work", &seen, 0.0, 2.0);
        let p = told("1 Mbit/s, 120 ms, work", &seen, 2.0, 32.0);
        assert!(p.middle < 80.0 && p.most < 300.0);
    }

    #[test]
    fn a_restless_line_is_not_taken_for_a_slow_one() {
        // Reports up to 30 ms late, and every two seconds nothing at all for a fifth of a second.
        fn speed(t: f64) -> f64 { if t % 2.0 < 0.2 { 1.0 } else { 3e6 } }
        fn late(n: u32) -> f64 { (n * 7919 % 31) as f64 / 1e3 }
        let p = told("24 Mbit/s, restless, film", &play(Line { speed, trip: |_| 0.03, late }, film, 22), 2.0, 22.0);
        assert!(p.rate > 25.0 && p.bytes > 400e3);
        let seen = play(Line { speed, trip: |_| 0.03, late }, work, 32);
        told("24 Mbit/s, restless, work", &seen, 2.0, 32.0);
        let windows: Vec<&Seen> = seen.iter().filter(|s| s.sent > 2.0 && s.best > 1000).collect();
        println!("new windows of 90 KB sent with {:?} KB", windows.iter().map(|s| s.bytes / 1000).collect::<Vec<_>>());
        assert!(windows.iter().all(|s| s.bytes > 30_000));
    }

    #[test]
    fn a_line_that_breaks_down_comes_back() {
        fn speed(t: f64) -> f64 { if (5.0..9.0).contains(&t) { 1e3 } else { 1e6 } }
        let seen = play(Line { speed, trip: |_| 0.04, late: never }, film, 16);
        told("8 Mbit/s, 40 ms, film", &seen, 1.0, 4.9);
        let during = told("only 8 kbit/s are left", &seen, 5.0, 8.9);
        told("half a second after", &seen, 9.0, 9.5);
        let after = told("then", &seen, 9.5, 16.0);
        assert!(during.bytes * 3.9 < 100e3, "the broken line was filled up");
        assert!(after.rate > 28.0 && after.most < 100.0);
    }

    #[test]
    fn a_line_that_becomes_longer_or_narrower_is_learned_again() {
        let seen = play(Line { speed: |_| 1e6, trip: |t| if t < 5.0 { 0.02 } else { 0.22 }, late: never }, film, 15);
        told("the way becomes 220 ms long", &seen, 5.0, 8.0);
        let p = told("then", &seen, 9.0, 15.0);
        assert!(p.rate > 25.0 && p.bytes > 200e3);
        let seen = play(Line { speed: |t| if t < 5.0 { 1e6 } else { 100e3 }, trip: |_| 0.04, late: never }, film, 12);
        told("the line falls to 800 kbit/s", &seen, 5.0, 6.0);
        let p = told("then", &seen, 6.0, 12.0);
        assert!(p.rate > 12.0 && p.most < 250.0);
    }
}
