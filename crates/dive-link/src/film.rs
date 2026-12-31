//! Pictures on their way from host to controller, and how many of them may be under way.

use std::time::Duration;

use bytes::{Buf, Bytes};
use iroh::endpoint::{Connection, PathId};
use tokio::{
    select,
    sync::{mpsc, oneshot},
    task::JoinSet,
    time::Instant,
};

/// A longer one is refused.
pub const MAX_PICTURE: usize = 8 << 20;
pub const PICTURE_HEAD: usize = 13;

/// What may be under way goes out in so many pieces, and none of them is smaller than a packet. All that may lie unread at the other side
/// (`net::PIECES`) stay below `net::UNREAD`, otherwise a device that stops reading pictures would get no control messages either.
const PIECES: f64 = 16.0;
pub const PIECE: (f64, f64) = (1200.0, 57_344.0);
/// Data that waits behind other data arrives late. When all pieces have come late by `LATE` for as long as `HOLD` and half a round trip, less is
/// sent, so that `REST` is left. Radio adds some 30 ms of its own under load, smaller limits would take that for a full line.
const LATE: Duration = Duration::from_millis(60);
const REST: Duration = Duration::from_millis(40);
const HOLD: Duration = Duration::from_millis(70);
/// In the first round trip after a cut the window grows by this part, in the second by twice as much, and so on up to the double.
const GROWTH: f64 = 1.0 / 16.0;
/// When less was sent this often and it has not helped, the delay may not be made here, and one piece goes alone to see.
const TRIES: u32 = 2;
/// What has come counts half after so many seconds of waiting for it, and once more after each cut.
const MEMORY: f64 = 0.5;

/// A compressed picture on its way from host to controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet { pub n: u32, pub key: bool, pub w: u16, pub h: u16, pub data: Vec<u8> }

impl Packet {
    fn head(&self) -> [u8; PICTURE_HEAD] {
        let mut head = [0; PICTURE_HEAD];
        head[..4].copy_from_slice(&self.n.to_be_bytes());
        head[4] = self.key.into();
        head[5..7].copy_from_slice(&self.w.to_be_bytes());
        head[7..9].copy_from_slice(&self.h.to_be_bytes());
        head[9..].copy_from_slice(&(self.data.len() as u32).to_be_bytes());
        head
    }

    /// From head and body in one piece.
    pub(crate) fn read(mut message: Vec<u8>) -> Self {
        let data = message.split_off(PICTURE_HEAD);
        let two = |at: usize| u16::from_be_bytes([message[at], message[at + 1]]);
        Self { n: u32::from_be_bytes([message[0], message[1], message[2], message[3]]), key: message[4] & 1 == 1, w: two(5), h: two(7), data }
    }
}

/// Writes the pictures one after the other and answers when the next one may come. They are cut into pieces, each in a stream of its own: the
/// transport confirms whole streams, so it is always known how much is under way. Whatever else is said can go in between.
/// A picture that was begun is always finished, also when the caller has gone.
pub async fn show(conn: Connection, mut queue: mpsc::Receiver<(Packet, oneshot::Sender<()>)>) {
    let work = async {
        let mut line = Line { conn: conn.clone(), way: None, room: 0.0, pieces: JoinSet::new(), under_way: 0.0, pace: Pace::new(Instant::now()) };
        while let Some((packet, taken)) = queue.recv().await {
            let mut row = Bytes::copy_from_slice(&packet.head()).chain(Bytes::from(packet.data));
            while row.has_remaining() {
                let size = (line.ready().await? / PIECES).clamp(PIECE.0, PIECE.1) as usize;
                line.send(row.copy_to_bytes(size.min(row.remaining()))).await?;
            }
            line.ready().await?;
            let _ = taken.send(());
        }
        Some(())
    };
    select! { _ = work => {} _ = conn.closed() => {} }
}

struct Line {
    conn: Connection,
    way: Option<PathId>,
    /// What the transport allows to be under way.
    room: f64,
    pieces: JoinSet<Piece>,
    under_way: f64,
    pace: Pace,
}

/// A piece that was sent at `start` and whose confirmation came at `end`.
pub struct Piece { pub size: f64, pub start: Instant, pub end: Instant }

impl Line {
    async fn send(&mut self, piece: Bytes) -> Option<()> {
        let mut stream = self.conn.open_uni().await.ok()?;
        let _ = stream.set_incremental(false);
        let (size, start) = (piece.len() as f64, Instant::now());
        self.under_way += size;
        stream.write_chunk(piece).await.ok()?;
        stream.finish().ok()?;
        self.pieces.spawn(async move { let _ = stream.stopped().await; Piece { size, start, end: Instant::now() } });
        Some(())
    }

    /// Waits until more may be sent. Tells how much may be under way.
    async fn ready(&mut self) -> Option<f64> {
        loop {
            while let Some(piece) = self.pieces.try_join_next() { self.arrived(piece.ok()?); }
            let most = self.most();
            if self.under_way <= most { return Some(most); }
            let piece = self.pieces.join_next().await?.ok()?;
            self.arrived(piece);
        }
    }

    fn arrived(&mut self, piece: Piece) {
        self.under_way -= piece.size;
        self.pace.learn(&piece);
    }

    fn most(&mut self) -> f64 {
        if let Some(way) = self.conn.paths().iter().find(|w| w.is_selected()) {
            if self.way != Some(way.id()) { (self.way, self.pace) = (Some(way.id()), Pace::new(Instant::now())); }
            self.room = way.stats().cwnd as f64;
        }
        self.room.min(self.pace.window)
    }
}

/// Decides how much may be under way. A line that is slower than the pictures collects them in front of its narrowest place, for seconds in the
/// networks of phones and in relays. Nobody can take them back from there, and the user sees the past.
pub struct Pace {
    pub window: f64,
    /// The window before the first of the cuts that are being tried.
    before: f64,
    /// The time that a piece needs when none of our data is in front of it, and the shortest one ever.
    least: Duration,
    shortest: Duration,
    begin: Instant,
    /// Since when all pieces have come late.
    late: Option<Instant>,
    /// What has come lately, in how many seconds in which something was due, and when the last piece came.
    got: f64,
    waited: f64,
    last: Instant,
    /// Cuts that have not helped, when the last one was and how long a piece needed then.
    vain: u32,
    cut: Instant,
    needed: Duration,
    /// Since when nothing is sent until all has arrived, and then a single piece. With it the window after the cuts.
    alone: Option<(Instant, f64)>,
}

impl Pace {
    pub fn new(begin: Instant) -> Self {
        Self {
            window: f64::INFINITY, before: f64::INFINITY, least: Duration::MAX, shortest: Duration::MAX, begin, late: None, got: 0.0, waited: 0.0, last: begin,
            vain: 0, cut: begin, needed: Duration::ZERO, alone: None,
        }
    }

    pub fn learn(&mut self, piece: &Piece) {
        // It has taken the way that was used before.
        if piece.start < self.begin { return; }
        let time = piece.end.saturating_duration_since(piece.start).max(Duration::from_micros(1));
        (self.least, self.shortest) = (self.least.min(time), self.shortest.min(time));
        // On an empty line it would have come after the shortest time. Only what is longer than that belongs to the speed.
        let waited = piece.end.saturating_duration_since(self.last.max(piece.start + self.least)).as_secs_f64();
        let old = 0.5f64.powf(waited / MEMORY);
        (self.got, self.waited, self.last) = (self.got * old + piece.size, self.waited * old + waited, self.last.max(piece.end));
        if let Some((alone, small)) = self.alone {
            if piece.start < alone { return; }
            // As fast as ever: our own data was in the way, and the cuts were right. Otherwise somebody else fills the line or the way has become
            // longer. The time of any other piece would count our own data as a part of the way, a little more each time, and it would never leave.
            self.window = if time <= self.shortest + LATE { small } else { self.before };
            (self.least, self.cut, self.alone, self.late, self.vain) = (time, piece.start, None, None, 0);
            return;
        }
        if time <= self.least + LATE {
            let round_trips = piece.end.saturating_duration_since(self.cut).div_duration_f64(time);
            self.window += piece.size * (round_trips * GROWTH).min(1.0);
            (self.late, self.vain) = (None, 0);
            return;
        }
        let since = *self.late.get_or_insert(piece.end);
        if piece.end.saturating_duration_since(since) < HOLD.max(self.least / 2) { return; }
        if self.vain == 0 { self.before = self.window; }
        self.window = self.window.min(self.got / self.waited.max(1e-6) * (self.least + REST).as_secs_f64());
        // What was sent before the last cut does not show whether it has helped.
        if self.vain > 0 && piece.start <= self.cut { return; }
        self.vain = if time < self.needed.mul_f64(0.8) { 1 } else { self.vain + 1 };
        (self.cut, self.needed, self.late, self.got, self.waited) = (piece.end, time, Some(piece.end), self.got / 2.0, self.waited / 2.0);
        if self.vain > TRIES { (self.alone, self.window) = (Some((piece.end, self.window)), 0.0); }
    }
}
