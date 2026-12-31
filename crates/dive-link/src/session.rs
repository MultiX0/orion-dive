//! One connection between two paired devices and the channels in it: control messages, pictures, quick messages.

use std::{
    future::{Future, pending},
    sync::{Arc, Mutex as Lock},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use bytes::Bytes;
use dive_proto::{MAX_MESSAGE, Quick};
use iroh::{
    Endpoint,
    endpoint::{Connection, ConnectionError, RecvStream, VarInt},
};
use serde::{Serialize, de::DeserializeOwned};
use tokio::{
    select,
    sync::{Mutex, mpsc, oneshot, watch},
    time::sleep,
};

use crate::{LOST, film::{self, MAX_PICTURE, PICTURE_HEAD, Packet}};

const MESSAGE_HEAD: usize = 4;
/// Control messages that may wait for a slow line before `send` waits too.
const QUEUE: usize = 64;
/// After `close` the messages that were sent before get this long to arrive.
const LAST_WORDS: Duration = Duration::from_millis(500);
/// How often the way and the round trip time are looked at.
const LOOK: Duration = Duration::from_millis(500);
/// Looks without anything new from the other side after which the line is dead, although both sides ask every second: after 4 to 4.5 seconds. Counted and
/// not measured, so that a computer that was asleep or busy does not blame the line.
const SILENT: u32 = 8;
/// A quick message that is at most this much older than the newest one was overtaken. A larger step back is a new count.
const OVERTAKEN: u32 = 64;
/// How deep lists and maps may lie in each other. The library allows 1024, which overflows the stack in a debug build, and
/// that ends the whole program.
const DEEP: usize = 32;

/// The way between the devices. A round trip of 0 is not measured yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Path { pub direct: bool, pub round_trip_ms: u32 }

/// One connection between two paired devices. Cheap to clone, all parts can be used at the same time.
/// Dropping the last clone ends the connection.
#[derive(Clone)]
pub struct Session { inner: Arc<Inner> }

struct Inner {
    conn: Connection,
    peer: String,
    over: Arc<Over>,
    control: mpsc::Sender<Bytes>,
    inbox: Mutex<Inbox>,
    pictures: mpsc::Sender<(Packet, oneshot::Sender<()>)>,
    film: Mutex<Reader>,
    newest: Lock<[Option<u32>; 2]>,
    path: watch::Receiver<Path>,
    /// The connection works only as long as its endpoint lives.
    _endpoint: Endpoint,
}

/// Why this side has ended the connection, once it has.
type Over = watch::Sender<Option<String>>;

/// The other half of the control stream. The host has it only when the controller has opened the stream.
struct Inbox { coming: Option<oneshot::Receiver<RecvStream>>, reader: Option<Reader> }

impl Session {
    /// The controller `opens` the control stream. `link` ends all sessions of this device, and it is held here until the last words are said.
    pub(crate) fn start(endpoint: Endpoint, conn: Connection, opens: bool, link: watch::Receiver<bool>) -> Self {
        let (control, queue) = mpsc::channel(QUEUE);
        let (back, coming) = oneshot::channel();
        let (pictures, film) = mpsc::channel(1);
        let over = Arc::new(watch::Sender::new(None));
        let (way, path) = watch::channel(look(&conn).unwrap_or_default());
        tokio::spawn(speak(conn.clone(), opens, back, queue, over.subscribe(), link.clone()));
        tokio::spawn(film::show(conn.clone(), film));
        tokio::spawn(follow(conn.clone(), way, over.clone(), link));
        Self { inner: Arc::new(Inner {
            peer: conn.remote_id().to_string(), film: Mutex::new(Reader::new(Source::Row(conn.clone(), None))), conn, over, control,
            inbox: Mutex::new(Inbox { coming: Some(coming), reader: None }), pictures, newest: Lock::new([None; 2]), path, _endpoint: endpoint,
        }) }
    }

    /// Public key of the other device.
    pub fn peer(&self) -> &str { &self.inner.peer }

    /// Control messages, in order. Returns when the message is in the queue, which waits only when many are queued already.
    pub async fn send<T: Serialize + Sync>(&self, message: &T) -> Result<()> {
        let message = frame(message, MAX_MESSAGE)?;
        if self.is_over() { bail!("the connection is over"); }
        self.inner.control.send(message.into()).await.ok().context("the connection is over")
    }

    /// `None` when the connection is over. Messages that are not a `T` are skipped.
    pub async fn receive<T: DeserializeOwned>(&self) -> Option<T> {
        self.until_over(async {
            let mut inbox = self.inner.inbox.lock().await;
            if let Some(stream) = &mut inbox.coming {
                let stream = stream.await.ok();
                *inbox = Inbox { coming: None, reader: stream.map(|s| Reader::new(Source::Stream(s))) };
            }
            let reader = inbox.reader.as_mut()?;
            loop {
                let message = self.next(reader, MESSAGE_HEAD, MAX_MESSAGE).await?;
                if let Some(message) = read(&message[MESSAGE_HEAD..]) { return Some(message); }
            }
        }).await
    }

    /// Returns when the line is ready for the next one, so a slow line slows the caller down. Then no more than some 50 ms of data wait on the way.
    /// A caller that takes its next picture only now shows the present as well as the line allows.
    pub async fn send_picture(&self, packet: Packet) -> Result<()> {
        if packet.data.len() > MAX_PICTURE { bail!("a picture of {} bytes is too long, {MAX_PICTURE} are allowed", packet.data.len()); }
        let (taken, done) = oneshot::channel();
        self.until_over(async { self.inner.pictures.send((packet, taken)).await.ok()?; done.await.ok() }).await.context("the connection is over")
    }

    pub async fn receive_picture(&self) -> Option<Packet> {
        self.until_over(async {
            let mut film = self.inner.film.lock().await;
            self.next(&mut film, PICTURE_HEAD, MAX_PICTURE).await.map(Packet::read)
        }).await
    }

    /// Never waits. May be lost.
    pub fn send_quick(&self, message: Quick) {
        if self.is_over() { return; }
        if let Ok(message) = rmp_serde::to_vec_named(&message) { let _ = self.inner.conn.send_datagram(message.into()); }
    }

    /// `None` when the connection is over. Messages that were overtaken by a newer one are skipped.
    pub async fn receive_quick(&self) -> Option<Quick> {
        self.until_over(async {
            loop {
                let message = self.inner.conn.read_datagram().await.ok()?;
                if let Some(message) = read(&message) && self.is_newest(&message) { return Some(message); }
            }
        }).await
    }

    /// Changes when the way between the devices changes, or its round trip time by more than an eighth.
    pub fn path(&self) -> watch::Receiver<Path> { self.inner.path.clone() }

    /// Ends the connection. The other side sees the reason. From now on nothing is received here; what was sent before still arrives if the line allows.
    pub fn close(&self, reason: &str) { if self.inner.conn.close_reason().is_none() { end(&self.inner.over, reason); } }

    /// Waits for the end and tells why: the reason given to `close` on either side, `REFUSED`, or `LOST` when the line went dead.
    pub async fn closed(&self) -> String {
        let reason = select! {
            biased;
            () = ended(self.inner.over.subscribe()) => self.inner.over.borrow().clone().unwrap_or_default(),
            end = self.inner.conn.closed() => match end {
                ConnectionError::ApplicationClosed(end) => String::from_utf8_lossy(&end.reason).into_owned(),
                ConnectionError::LocallyClosed => String::new(),
                _ => LOST.into(),
            },
        };
        if reason.is_empty() { "closed".into() } else { reason }
    }

    fn is_over(&self) -> bool { self.inner.over.borrow().is_some() }

    async fn until_over<T>(&self, work: impl Future<Output = Option<T>>) -> Option<T> {
        select! { biased; () = ended(self.inner.over.subscribe()) => None, found = work => found }
    }

    /// The next message of a stream. One that is too long cannot be skipped safely and ends the connection.
    async fn next(&self, reader: &mut Reader, head: usize, most: usize) -> Option<Vec<u8>> {
        reader.next(head, most).await.unwrap_or_else(|TooLong| { self.close("a message was too long"); None })
    }

    fn is_newest(&self, message: &Quick) -> bool {
        let (kind, n) = match message { Quick::Move { n, .. } => (0, *n), Quick::Pointer { n, .. } => (1, *n) };
        let newest = &mut self.inner.newest.lock().unwrap()[kind];
        if newest.is_some_and(|newest| newest.wrapping_sub(n) < OVERTAKEN) { return false; }
        *newest = Some(n);
        true
    }
}

/// Only the first reason counts.
fn end(over: &Over, reason: &str) {
    over.send_if_modified(|over| {
        let first = over.is_none();
        if first { *over = Some(reason.into()); }
        first
    });
}

async fn ended(mut over: watch::Receiver<Option<String>>) { let _ = over.wait_for(Option::is_some).await; }

/// A message with its length in front.
pub(crate) fn frame(message: &impl Serialize, most: usize) -> Result<Vec<u8>> {
    let mut out = vec![0; MESSAGE_HEAD];
    rmp_serde::encode::write_named(&mut out, message)?;
    let length = out.len() - MESSAGE_HEAD;
    if length > most { bail!("a message of {length} bytes is too long, {most} are allowed"); }
    out[..MESSAGE_HEAD].copy_from_slice(&(length as u32).to_be_bytes());
    Ok(out)
}

/// What a message says, `None` when it is not a `T`. The other side may have made it to do harm.
pub(crate) fn read<T: DeserializeOwned>(message: &[u8]) -> Option<T> {
    let mut message = rmp_serde::Deserializer::from_read_ref(message);
    message.set_max_depth(DEEP);
    T::deserialize(&mut message).ok()
}

pub(crate) struct TooLong;

/// Cuts what comes in into messages. What has arrived of an unfinished one stays here when the caller stops waiting.
pub(crate) struct Reader { from: Source, have: Vec<u8> }

pub(crate) enum Source {
    Stream(RecvStream),
    /// All one-way streams of a connection, one after the other.
    Row(Connection, Option<RecvStream>),
}

impl Reader {
    pub fn new(from: Source) -> Self { Self { from, have: Vec::new() } }

    /// Head and body of the next message, `None` at the end. The last four bytes of the head are the length of the body.
    pub async fn next(&mut self, head: usize, most: usize) -> Result<Option<Vec<u8>>, TooLong> {
        if self.fill(head).await.is_none() { return Ok(None); }
        let mut length = [0; 4];
        length.copy_from_slice(&self.have[head - 4..head]);
        let length = u32::from_be_bytes(length) as usize;
        if length > most { return Err(TooLong); }
        Ok(self.fill(head + length).await.map(|()| std::mem::take(&mut self.have)))
    }

    async fn fill(&mut self, size: usize) -> Option<()> {
        self.have.reserve_exact(size.saturating_sub(self.have.len()));
        while self.have.len() < size {
            let piece = self.from.read(size - self.have.len()).await?;
            self.have.extend_from_slice(&piece);
        }
        Some(())
    }
}

impl Source {
    async fn read(&mut self, most: usize) -> Option<Bytes> {
        match self {
            Source::Stream(stream) => stream.read_chunk(most).await.ok()?,
            Source::Row(conn, part) => loop {
                if part.is_none() { *part = Some(conn.accept_uni().await.ok()?); }
                match part.as_mut()?.read_chunk(most).await.ok()? { Some(piece) => return Some(piece), None => *part = None }
            },
        }
    }
}

/// Writes the control messages in order. At the end it lets the last ones arrive and cuts the line.
async fn speak(conn: Connection, opens: bool, back: oneshot::Sender<RecvStream>, mut queue: mpsc::Receiver<Bytes>, over: watch::Receiver<Option<String>>, _link: watch::Receiver<bool>) {
    let work = async {
        let (mut out, other) = if opens { conn.open_bi().await.ok()? } else { conn.accept_bi().await.ok()? };
        let _ = back.send(other);
        let _ = out.set_priority(1);
        // An empty message shows the stream to the host at once, so that it can speak first too.
        if opens { out.write_all(&[0; MESSAGE_HEAD]).await.ok()?; }
        loop {
            select! {
                biased;
                () = ended(over.clone()), if !queue.is_closed() => queue.close(),
                message = queue.recv() => match message { Some(message) => out.write_chunk(message).await.ok()?, None => break },
            }
        }
        let _ = out.finish();
        out.stopped().await.ok()
    };
    let cut = async {
        ended(over.clone()).await;
        sleep(LAST_WORDS).await;
    };
    select! { _ = work => {} () = cut => {} _ = conn.closed() => {} }
    // The transport would forget the reason of the other side.
    if conn.close_reason().is_some() { return; }
    let reason = over.borrow().clone().unwrap_or_default();
    conn.close(VarInt::from_u32(0), reason.as_bytes());
}

/// Keeps the way and the round trip time up to date, and ends the session when the line is dead or together with the link.
async fn follow(conn: Connection, way: watch::Sender<Path>, over: Arc<Over>, mut link: watch::Receiver<bool>) {
    let work = async {
        let (mut heard, mut silent) = (0, 0);
        loop {
            sleep(LOOK).await;
            let all = conn.stats().udp_rx.datagrams;
            (heard, silent) = (all, if all == heard { silent + 1 } else { 0 });
            if silent == SILENT { return end(&over, LOST); }
            let Some(now) = look(&conn) else { continue };
            way.send_if_modified(|old| {
                let news = now.direct != old.direct || now.round_trip_ms.abs_diff(old.round_trip_ms) > 1 + old.round_trip_ms / 8;
                if news { *old = now; }
                news
            });
        }
    };
    // A link that was dropped without `close` leaves its sessions alone.
    let closing = async { if link.wait_for(|closing| *closing).await.is_err() { pending().await } };
    select! { () = work => {}, () = closing => end(&over, ""), _ = conn.closed() => {}, () = way.closed() => {} }
}

fn look(conn: &Connection) -> Option<Path> {
    let ways = conn.paths();
    let way = ways.iter().find(|w| w.is_selected())?;
    Some(Path { direct: way.is_ip(), round_trip_ms: ((way.rtt().as_micros() + 500) / 1000).max(1) as u32 })
}
