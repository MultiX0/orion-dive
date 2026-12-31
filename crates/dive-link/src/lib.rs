//! Identity, pairing and the encrypted connection between two devices. See docs/PROTOCOL.md.

mod film;
mod key;
mod net;
mod pair;
mod session;
#[cfg(test)]
mod tests;

use std::{collections::VecDeque, net::IpAddr, path::PathBuf, sync::{Arc, atomic::{AtomicBool, Ordering}}, time::Duration};

use anyhow::{Context, Result, bail};
use dive_proto::{ALPN, Card};
use iroh::{Endpoint, EndpointId, endpoint::{Connection, VarInt}};
use tokio::{sync::{Mutex, mpsc, watch}, task::{AbortHandle, JoinSet}, time::{Instant, sleep, timeout, timeout_at}};

pub use film::Packet;
use net::{HERE, Net};
pub use pair::Invitation;
pub use session::{Path, Session};

pub const CODE_LIFE: Duration = Duration::from_secs(120);
/// What `Session::closed` says when the host does not allow this device.
pub const REFUSED: &str = "refused";
/// What it says when the line went dead.
pub const LOST: &str = "lost";

/// A device that does not finish its greeting in this time is dropped.
const GREETING: Duration = Duration::from_secs(10);
const MOST_GREETINGS: usize = 64;
/// Connections that wait for `accept`.
const MOST_WAITING: usize = 16;
/// Pause between two attempts to connect.
const AGAIN: Duration = Duration::from_millis(300);
/// How long the others are waited for when this device goes, twice.
const GOODBYE: Duration = Duration::from_secs(1);

pub struct Options {
    /// Private key of this device. Made on first use, readable only by the user.
    pub key_file: PathBuf,
    /// Without relays and address lookup, for tests on one computer.
    pub local_only: bool,
}

/// Why a pairing code did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairError { WrongCode, Expired, NotFound }

impl std::fmt::Display for PairError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self { PairError::WrongCode => "the code is wrong", PairError::Expired => "the code is no longer valid", PairError::NotFound => "no device shows this code" })
    }
}

impl std::error::Error for PairError {}

/// This device on the network.
#[derive(Clone)]
pub struct Link { inner: Arc<Inner> }

struct Inner {
    net: Net,
    /// Set by the first `accept`. Until then nobody is let in.
    open: Arc<AtomicBool>,
    waiting: Mutex<mpsc::Receiver<Connection>>,
    door: AbortHandle,
    stop: watch::Sender<bool>,
}

impl Drop for Inner {
    fn drop(&mut self) { self.door.abort(); }
}

impl Link {
    pub async fn start(options: Options) -> Result<Self> { Self::start_at(options, HERE).await }

    async fn start_at(options: Options, here: IpAddr) -> Result<Self> {
        let key = key::load(&options.key_file)?;
        let net = Net::open(key, ALPN, options.local_only.then_some(here), None).await.context("the network cannot be used")?;
        let (open, (guests, waiting)) = (Arc::new(AtomicBool::new(false)), mpsc::channel(MOST_WAITING));
        let door = tokio::spawn(let_in(net.endpoint.clone(), open.clone(), guests)).abort_handle();
        Ok(Self { inner: Arc::new(Inner { net, open, waiting: Mutex::new(waiting), door, stop: watch::Sender::new(false) }) })
    }

    /// The public key as text.
    pub fn id(&self) -> String { self.inner.net.endpoint.id().to_string() }

    /// Host side of pairing. The id in the card is filled in here. Returns when the code works: on the internet after one or two seconds, and after some
    /// four more when the program has only just started.
    pub async fn invite(&self, me: Card) -> Result<Invitation> { self.invite_for(me, CODE_LIFE).await }

    async fn invite_for(&self, me: Card, life: Duration) -> Result<Invitation> { Invitation::new(&self.inner.net, me, life, self.inner.stop.subscribe()).await }

    /// Controller side of pairing. Accepts the code with or without dash, in any case, and as the text of the QR picture.
    pub async fn enter(&self, me: Card, code: &str) -> Result<Card, PairError> { pair::enter(&self.inner.net, me, code).await }

    /// Connects to a paired host. Tries for at most `patience`.
    /// A host that does not allow this device ends the session at once, and `Session::closed` says `REFUSED`: only its first message shows that it does.
    pub async fn connect(&self, id: &str, patience: Duration) -> Result<Session> {
        let net = &self.inner.net;
        let id: EndpointId = id.parse().ok().context("this is not the id of a device")?;
        if id == net.endpoint.id() { bail!("this device cannot connect to itself"); }
        let end = Instant::now() + patience;
        loop {
            match timeout_at(end, net.endpoint.connect(net.address(id), ALPN)).await {
                Ok(Ok(conn)) => return Ok(self.session(conn, true)),
                Ok(Err(e)) if net.endpoint.is_closed() || Instant::now() + AGAIN >= end => return Err(e).context("the device does not answer"),
                Ok(Err(_)) => sleep(AGAIN).await,
                Err(_) => bail!("the device does not answer"),
            }
        }
    }

    /// The next connection of a device for which `allowed` says yes. Others are closed before anything of theirs is read. `None` after `close`.
    pub async fn accept(&self, allowed: &(dyn Fn(&str) -> bool + Send + Sync)) -> Option<Session> {
        self.inner.open.store(true, Ordering::Relaxed);
        let mut waiting = self.inner.waiting.lock().await;
        loop {
            let conn = waiting.recv().await?;
            if conn.close_reason().is_some() { continue; }
            if allowed(&conn.remote_id().to_string()) { return Some(self.session(conn, false)); }
            conn.close(VarInt::from_u32(1), REFUSED.as_bytes());
        }
    }

    fn session(&self, conn: Connection, opens: bool) -> Session { Session::start(self.inner.net.endpoint.clone(), conn, opens, self.inner.stop.subscribe()) }

    /// Tells the transport that the device may have moved to another network. Needed only where programs are not told, which is Android.
    pub async fn network_changed(&self) { self.inner.net.endpoint.network_change().await }

    /// Ends all connections and withdraws all codes. Messages and reasons that are on their way still arrive if the line allows.
    pub async fn close(&self) {
        self.inner.door.abort();
        self.inner.stop.send_replace(true);
        let _ = timeout(GOODBYE, self.inner.stop.closed()).await;
        let _ = timeout(GOODBYE, self.inner.net.endpoint.close()).await;
    }
}

/// Greets everybody at the same time, so that a device that stays silent does not hold up the others. When there are too many, the oldest goes: whoever
/// means it is through in a few round trips, and a stranger with many unfinished greetings does not keep the door shut.
async fn let_in(endpoint: Endpoint, open: Arc<AtomicBool>, guests: mpsc::Sender<Connection>) {
    let (mut greetings, mut order) = (JoinSet::new(), VecDeque::<AbortHandle>::new());
    while let Some(incoming) = endpoint.accept().await {
        while greetings.try_join_next().is_some() {}
        if !open.load(Ordering::Relaxed) { incoming.refuse(); continue; }
        order.retain(|greeting| !greeting.is_finished());
        if order.len() >= MOST_GREETINGS && let Some(oldest) = order.pop_front() { oldest.abort(); }
        let guests = guests.clone();
        order.push_back(greetings.spawn(async move {
            let Ok(Some(conn)) = timeout(GREETING, async { incoming.accept().ok()?.await.ok() }).await else { return };
            if let Err(full) = guests.try_send(conn) { full.into_inner().close(VarInt::from_u32(1), b"too many"); }
        }));
    }
}
