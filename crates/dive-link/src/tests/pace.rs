//! The pace of the pictures on a line that exists only in numbers, so that nothing else on the computer can disturb it.
//! The delays and shares: cargo test -p dive-link pace -- --nocapture --test-threads 1

use std::{collections::VecDeque, time::Duration};

use tokio::time::Instant;

use crate::film::{PIECE, Pace, Piece};

const PACKET: f64 = 1200.0;

/// Whatever is sent waits for what was sent before it, however much that is. Speeds in bytes per second, times in seconds, the trip goes there and back.
struct Model {
    rate: f64,
    trip: f64,
    /// Up to so much is added by the radio, each time something else.
    radio: f64,
    /// A computer that is busy with other things looks only every so often.
    glance: f64,
    /// When the packets of a second user are confirmed. It sends a new one for each.
    other: VecDeque<f64>,
    begin: Instant,
    now: f64,
    free: f64,
    last: f64,
    dice: u32,
    room: f64,
    /// With each piece when the picture was made that it ends.
    row: VecDeque<(Piece, Option<f64>)>,
    under_way: f64,
    pace: Pace,
}

/// The part of the line that the pictures used, and how old they were on arrival.
struct Seen { used: f64, median: f64, most: f64 }

impl Model {
    fn new(mbit: f64, trip: f64) -> Self {
        let begin = Instant::now();
        Self {
            rate: mbit * 125_000.0, trip, radio: 0.0, glance: 0.0, other: VecDeque::new(), begin, now: 0.0, free: 0.0, last: 0.0, dice: 1, room: 10.0 * PACKET,
            row: VecDeque::new(), under_way: 0.0, pace: Pace::new(begin),
        }
    }

    fn at(&self, seconds: f64) -> Instant { self.begin + Duration::from_secs_f64(seconds) }

    /// A download that keeps so many seconds of data waiting when it is alone.
    fn other_comes(&mut self, wait: f64) { self.other = vec![self.now; (self.rate * (self.trip + wait) / PACKET) as usize].into(); }

    /// When the confirmation is back.
    fn carry(&mut self, size: f64) -> f64 {
        while let Some(&at) = self.other.front().filter(|at| **at <= self.now) {
            self.other.pop_front();
            self.free = self.free.max(at) + PACKET / self.rate;
            self.other.push_back(self.free + self.trip);
        }
        self.free = self.free.max(self.now) + size / self.rate;
        self.dice = self.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut end = self.free + self.trip + self.radio * f64::from(self.dice >> 8) / f64::from(1 << 24);
        if self.glance > 0.0 { end = (end / self.glance).ceil() * self.glance; }
        self.last = self.last.max(end);
        self.last
    }

    /// A picture every 33 ms, or as soon as the last one is taken over. The transport begins with ten packets and doubles its
    /// window up to a megabyte while it is used.
    fn run(&mut self, seconds: f64, picture: f64) -> Seen {
        let (until, mut arrived, mut ages) = (self.now + seconds, 0.0, Vec::new());
        let (mut made, mut left) = (self.now, picture);
        while self.now < until {
            let most = self.pace.window.min(self.room);
            if self.under_way <= most && left == 0.0 { (made, left) = (self.now.max(made + 0.033), picture); }
            if self.under_way <= most && made <= self.now {
                let size = (most / 16.0).clamp(PIECE.0, PIECE.1).min(left).floor();
                left -= size;
                self.under_way += size;
                let end = self.carry(size);
                self.row.push_back((Piece { size, start: self.at(self.now), end: self.at(end) }, (left == 0.0).then_some(made)));
                continue;
            }
            let next = self.row.front().map_or(f64::INFINITY, |(piece, _)| (piece.end - self.begin).as_secs_f64());
            if made > self.now && made < next { self.now = made; continue; }
            let (piece, ends) = self.row.pop_front().unwrap();
            self.now = self.now.max(next);
            if self.under_way > self.room / 2.0 { self.room = (self.room + piece.size).min(1e6); }
            self.under_way -= piece.size;
            arrived += piece.size;
            if let Some(made) = ends { ages.push(self.now - self.trip / 2.0 - made); }
            self.pace.learn(&piece);
        }
        // The rest of an unfinished picture is sent with the next stretch and counts for nobody.
        ages.sort_by(f64::total_cmp);
        let at = |part: f64| ages.get((ages.len().saturating_sub(1) as f64 * part) as usize).copied().unwrap_or(f64::INFINITY);
        Seen { used: arrived / seconds / self.rate, median: at(0.5), most: at(1.0) }
    }

    /// How old a picture is that has the line for itself.
    fn best(&self, picture: f64) -> f64 { picture / self.rate + self.trip / 2.0 }

    fn tell(&mut self, what: &str, seconds: f64, picture: f64) -> Seen {
        let seen = self.run(seconds, picture);
        println!("{what}: {:.0}% of the line, pictures {:.0} ms old, the oldest {:.0} ms, at best {:.0} ms", seen.used * 100.0, seen.median * 1e3, seen.most * 1e3, self.best(picture) * 1e3);
        seen
    }
}

#[test]
fn good_line_costs_nothing() {
    let mut line = Model::new(50.0, 0.02);
    line.run(4.0, 40_000.0);
    let seen = line.tell("50 Mbit/s, 20 ms, a fifth of it needed", 16.0, 40_000.0);
    assert!(seen.used > 0.18 && seen.most < line.best(40_000.0) + 0.005);
    let seen = line.tell("50 Mbit/s, 20 ms, more needed than there is", 16.0, 400_000.0);
    assert!(seen.used > 0.95 && seen.median < line.best(400_000.0) + 0.1);
}

#[test]
fn line_slower_than_the_pictures_shows_the_present() {
    for picture in [5_000.0, 20_000.0] {
        let mut line = Model::new(1.0, 0.12);
        line.tell("1 Mbit/s, 120 ms, the first 8 s", 8.0, picture);
        let seen = line.tell("1 Mbit/s, 120 ms, then", 30.0, picture);
        assert!(seen.used > 0.95 && seen.most < line.best(picture) + 0.15);
    }
}

#[test]
fn line_that_breaks_down_comes_back() {
    for picture in [40_000.0, 100_000.0] {
        let mut line = Model::new(10.0, 0.04);
        line.run(10.0, picture);
        line.rate /= 20.0;
        line.tell("10 Mbit/s, 40 ms, broken down to 0.5, the first 5 s", 5.0, picture);
        let seen = line.tell("10 Mbit/s, 40 ms, broken down to 0.5, then", 10.0, picture);
        assert!(seen.used > 0.8 && seen.median < line.best(picture) + 0.15);
        line.rate *= 20.0;
        line.run(2.0, picture);
        let seen = line.tell("back since 2 s", 3.0, picture);
        assert!(seen.used > 0.9 && seen.most < line.best(picture) + 0.12);
        // Nothing arrives for two seconds.
        line.free = line.free.max(line.now) + 2.0;
        line.run(3.0, picture);
        let seen = line.tell("dead for 2 s, back since 1 s", 3.0, picture);
        assert!(seen.used > 0.9 && seen.most < line.best(picture) + 0.12);
    }
}

#[test]
fn second_user_gets_a_share_and_leaves_no_delay_behind() {
    for (wait, picture) in [(0.05, 40_000.0), (0.05, 100_000.0), (0.2, 40_000.0), (0.2, 100_000.0)] {
        let mut line = Model::new(10.0, 0.04);
        line.run(10.0, picture);
        line.other_comes(wait);
        line.run(5.0, picture);
        println!("10 Mbit/s, 40 ms, a second user with {:.0} ms of data waiting", wait * 1e3);
        let seen = line.tell("    both", 55.0, picture);
        // The two wait for each other. What the pictures add themselves must stay small.
        assert!(seen.used > 0.2 && seen.median < 3.5 * line.best(picture) + 2.0 * wait, "{:.2} used, {:.3} s old", seen.used, seen.median);
        line.other.clear();
        line.run(3.0, picture);
        let seen = line.tell("    alone again since 3 s", 10.0, picture);
        assert!(seen.used > 0.9 && seen.median < line.best(picture) + 0.12, "{:.2} used, {:.3} s old", seen.used, seen.median);
    }
}

#[test]
fn delay_of_the_radio_does_not_count_as_a_full_line() {
    for (mbit, trip, picture) in [(10.0, 0.04, 40_000.0), (10.0, 0.04, 100_000.0), (50.0, 0.02, 400_000.0)] {
        let mut line = Model::new(mbit, trip);
        line.radio = 0.03;
        line.run(4.0, picture);
        let seen = line.tell(&format!("{mbit} Mbit/s, {:.0} ms and up to 30 by the radio", trip * 1e3), 20.0, picture);
        assert!(seen.used > 0.95 && seen.median < line.best(picture) + 0.12);
    }
}

#[test]
fn full_lines_are_used_and_nothing_waits_long() {
    for (mbit, trip) in [(0.4, 0.32), (0.4, 0.04), (2.0, 0.08), (10.0, 0.01), (10.0, 0.08), (50.0, 0.05), (100.0, 0.02)] {
        let mut line = Model::new(mbit, trip);
        let picture = line.rate / 10.0;
        // Until the speed is found.
        line.run(3.0 + 5.0 / mbit, picture);
        let seen = line.run(60.0, picture);
        assert!(seen.used > 0.95 && seen.most < line.best(picture) + 0.15, "{mbit} Mbit/s, {trip} s: {:.2} used, {:.3} s old", seen.used, seen.most);
    }
}

#[test]
fn slower_line_is_noticed() {
    for (mbit, trip, picture, slower) in [
        (20.0, 0.04, 100_000.0, 10.0), (50.0, 0.01, 100_000.0, 10.0), (10.0, 0.16, 40_000.0, 5.0), (10.0, 0.16, 60_000.0, 4.0), (20.0, 0.16, 200_000.0, 4.0),
        (20.0, 0.1, 100_000.0, 7.0),
    ] {
        let mut line = Model::new(mbit, trip);
        line.run(10.0, picture);
        line.rate /= slower;
        // What is under way already cannot be called back.
        line.run(4.5, picture);
        let seen = line.run(8.0, picture);
        assert!(seen.used > 0.9 && seen.most < line.best(picture) + 0.25, "{mbit} Mbit/s, {trip} s: {:.2} used, {:.3} s old", seen.used, seen.most);
    }
}

#[test]
fn longer_way_does_not_count_as_a_full_line() {
    let mut line = Model::new(10.0, 0.02);
    line.run(10.0, 100_000.0);
    line.trip = 0.25;
    line.run(3.0, 100_000.0);
    let seen = line.run(5.0, 100_000.0);
    assert!(seen.used > 0.9 && seen.most < line.best(100_000.0) + 0.15, "{:.2} used, {:.3} s old", seen.used, seen.most);
}

#[test]
fn busy_computer_does_not_count_as_a_full_line() {
    for (mbit, trip) in [(2.0, 0.08), (10.0, 0.08), (10.0, 0.01), (50.0, 0.05)] {
        let mut line = Model::new(mbit, trip);
        line.glance = 0.1;
        let picture = line.rate / 10.0;
        line.run(5.0, picture);
        let seen = line.run(20.0, picture);
        assert!(seen.used > 0.6, "{mbit} Mbit/s, {trip} s: {:.2} used, {:.3} s old", seen.used, seen.most);
    }
}

/// Times of zero, confirmations before the sending, hours of silence and empty pieces.
#[test]
fn no_number_breaks_the_pace() {
    let mut x = 12345u64;
    let mut dice = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 11) as f64 / (1u64 << 53) as f64 };
    for _ in 0..300 {
        let begin = Instant::now();
        let (mut pace, mut now) = (Pace::new(begin), 0.0);
        for _ in 0..400 {
            now += [0.0, 0.0, 1e-9, 1e-3, 0.05, 3.0, 4000.0, 1e7][(dice() * 8.0) as usize] * dice();
            let took = [0.0, 1e-9, 0.01, 0.07, 0.3, 5.0, 1e6][(dice() * 7.0) as usize] * dice();
            let start = begin + Duration::from_secs_f64((now - took).max(0.0));
            let end = if dice() < 0.02 { begin } else { begin + Duration::from_secs_f64(now) };
            pace.learn(&Piece { size: [0.0, 1.0, PACKET, 57_344.0][(dice() * 4.0) as usize], start, end });
            assert!(pace.window >= 0.0, "{}", pace.window);
        }
    }
}
