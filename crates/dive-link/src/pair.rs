//! Pairing with a short code. The steps and why they are safe are in docs/PROTOCOL.md.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result, ensure};
use argon2::{Algorithm, Argon2, Params, Version};
use dive_proto::{Card, PAIR_ALPN};
use iroh::{
    EndpointId, SecretKey,
    endpoint::{Connection, ConnectionError, Incoming, VarInt},
};
use serde::{Deserialize, Serialize};
use tokio::{
    select,
    sync::watch,
    task::{JoinSet, spawn_blocking},
    time::{Instant, sleep, timeout, timeout_at},
};

use crate::{
    PairError,
    net::Net,
    session::{Reader, Source, frame, read as parse},
};

const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const LENGTH: usize = 8;
/// What stands before the code in the QR picture.
const PICTURE: &str = "orion-dive://pair/";
/// Settings of argon2id. Both devices must use the same, so they are part of the protocol.
const SALT: &[u8] = b"orion-dive pair 1";
const MEMORY_KIB: u32 = 19 * 1024;
const ROUNDS: u32 = 2;

const MOST_WRONG: u8 = 3;
const MOST_GUESTS: usize = 8;
const MAX_GREETING: usize = 4096;
/// For everything one device has to say, so that a silent one does not hold a place.
pub(crate) const TALK: Duration = Duration::from_secs(10);
/// The host passes the card on and waits this long before it answers. The first connection must find the device in the list.
const STORE: Duration = Duration::from_millis(150);
/// After its end a code is still answered with `EXPIRED` for this long. Without that, somebody who types slowly would read that no device shows it.
const AFTER: Duration = Duration::from_secs(60);
/// Until the host can be found from outside.
const REACHABLE: Duration = Duration::from_secs(10);
const OFFLINE: &str = "this device has no connection to the internet";
/// How long and how often the controller looks for the host. A key that nobody knows is not looked for longer than `UNKNOWN` times.
const SEARCH: Duration = Duration::from_secs(12);
const UNKNOWN: u32 = 5;
const AGAIN: Duration = Duration::from_millis(500);

const WRONG: &[u8] = b"wrong code";
const EXPIRED: &[u8] = b"expired";
/// The controller has the card of the host.
const DONE: &[u8] = b"done";

/// The only message of a pairing, sent once in each direction.
#[derive(Serialize, Deserialize)]
pub(crate) struct Greeting { pub card: Card, #[serde(with = "serde_bytes")] pub proof: [u8; 32] }

pub(crate) struct Keys { pub pair: SecretKey, pub proof: [u8; 32] }

impl Keys {
    /// Slow on purpose: it is what every guess costs.
    pub async fn of(code: String) -> Result<Self> {
        spawn_blocking(move || {
            let mut out = [0; 64];
            let settings = Params::new(MEMORY_KIB, ROUNDS, 1, Some(out.len())).map_err(anyhow::Error::msg)?;
            Argon2::new(Algorithm::Argon2id, Version::V0x13, settings).hash_password_into(code.as_bytes(), SALT, &mut out).map_err(anyhow::Error::msg)?;
            let (mut pair, mut proof) = ([0; 32], [0; 32]);
            pair.copy_from_slice(&out[..32]);
            proof.copy_from_slice(&out[32..]);
            Ok(Self { pair: SecretKey::from_bytes(&pair), proof })
        }).await?
    }

    /// Shows that the sender knows the code. The answering side is known to the controller only by the public key of the pairing, to the host by its own.
    pub fn proof(&self, role: &str, controller: EndpointId, answering: EndpointId) -> blake3::Hash {
        blake3::Hasher::new_keyed(&self.proof).update(role.as_bytes()).update(controller.as_bytes()).update(answering.as_bytes()).finalize()
    }
}

/// `heard`: the device that has used the code got the answer.
enum State { Open { wrong: u8 }, Used { card: Card, heard: bool }, Over }

impl State {
    fn is_open(&self) -> bool { matches!(self, State::Open { .. }) }
}

/// What the host knows about a code that it shows.
struct Door { me: Card, id: EndpointId, keys: Keys, until: Instant, state: watch::Sender<State> }

impl Door {
    /// Gives the code to this device. One step under one lock: of two devices at the same moment only one gets it. It may come back for an answer that
    /// was lost on the way, because the host has it on its list already.
    fn take(&self, card: &Card) -> bool {
        let mut again = false;
        self.state.send_if_modified(|state| {
            let free = state.is_open() && Instant::now() < self.until;
            if free { *state = State::Used { card: card.clone(), heard: false }; }
            again = matches!(state, State::Used { card: known, heard: false } if known.id == card.id);
            free
        }) || again
    }

    fn answer_was_heard(&self) {
        self.state.send_if_modified(|state| {
            if let State::Used { heard, .. } = state { *heard = true; }
            false
        });
    }

    fn end(&self) {
        self.state.send_if_modified(|state| {
            let open = state.is_open();
            if open { *state = State::Over; }
            open
        });
    }

    fn count_wrong(&self) {
        self.state.send_if_modified(|state| {
            let State::Open { wrong } = state else { return false };
            *wrong += 1;
            if *wrong < MOST_WRONG { return false; }
            *state = State::Over;
            true
        });
    }

    /// Hears one device out and answers it.
    async fn meet(self: Arc<Self>, incoming: Incoming) {
        let _ = timeout(TALK, async {
            let conn = incoming.accept().ok()?.await.ok()?;
            let (mut out, back) = conn.accept_bi().await.ok()?;
            let greeting = Reader::new(Source::Stream(back)).next(4, MAX_GREETING).await.ok()??;
            let controller = conn.remote_id();
            let Some(card) = self.check(&greeting[4..], controller) else {
                self.count_wrong();
                conn.close(VarInt::from_u32(1), WRONG);
                return Some(());
            };
            if !self.take(&card) {
                conn.close(VarInt::from_u32(1), EXPIRED);
                return Some(());
            }
            sleep(STORE).await;
            let answer = Greeting { card: self.me.clone(), proof: self.keys.proof("host", controller, self.id).into() };
            out.write_all(&frame(&answer, MAX_GREETING).ok()?).await.ok()?;
            out.finish().ok()?;
            if matches!(conn.closed().await, ConnectionError::ApplicationClosed(end) if end.reason == DONE) { self.answer_was_heard(); }
            Some(())
        }).await;
    }

    /// The card of the controller when it knows the code. Comparing two hashes takes the same time wherever they differ.
    fn check(&self, greeting: &[u8], controller: EndpointId) -> Option<Card> {
        let Greeting { card, proof } = parse(greeting)?;
        let right = blake3::Hash::from(proof) == self.keys.proof("controller", controller, self.keys.pair.public());
        (right && card.id == controller.to_string()).then_some(card)
    }
}

/// A code that is being shown. Dropping it withdraws the code.
pub struct Invitation { code: String, door: Arc<Door> }

impl Invitation {
    /// Shows a code for `life`. `stop` ends it early.
    pub(crate) async fn new(host: &Net, mut me: Card, life: Duration, stop: watch::Receiver<bool>) -> Result<Self> {
        let id = host.endpoint.id();
        me.id = id.to_string();
        ensure!(frame(&Greeting { card: me.clone(), proof: [255; 32] }, MAX_GREETING).is_ok(), "the name of this device is too long");
        let code = random()?;
        let keys = Keys::of(code.clone()).await?;
        ensure!(host.reachable(REACHABLE).await, OFFLINE);
        let net = Net::open(keys.pair.clone(), PAIR_ALPN, host.local, host.relay()).await?;
        ensure!(net.reachable(REACHABLE).await, OFFLINE);
        let door = Arc::new(Door { me, id, keys, until: Instant::now() + life, state: watch::Sender::new(State::Open { wrong: 0 }) });
        tokio::spawn(keep(net, door.clone(), stop));
        Ok(Self { code, door })
    }

    /// Eight characters, without the dash.
    pub fn code(&self) -> &str { &self.code }

    /// Waits until a device has used the code. `Err(PairError::Expired)` when nobody did in time or three devices gave a wrong proof.
    /// The device gets its answer a moment after this returns and may connect at once, so its card has to be in the list by then.
    pub async fn done(&mut self) -> Result<Card, PairError> {
        let mut state = self.door.state.subscribe();
        match &*state.wait_for(|state| !state.is_open()).await.map_err(|_| PairError::Expired)? {
            State::Used { card, .. } => Ok(card.clone()),
            _ => Err(PairError::Expired),
        }
    }
}

impl Drop for Invitation {
    fn drop(&mut self) { self.door.end(); }
}

/// Lets devices in one by one as long as the code is worth something, and a little longer to tell the late ones.
async fn keep(net: Net, door: Arc<Door>, mut stop: watch::Receiver<bool>) {
    let mut state = door.state.subscribe();
    let end = async {
        let ended = async { let _ = state.wait_for(|state| !state.is_open()).await; };
        if timeout_at(door.until, ended).await.is_err() { door.end(); }
        sleep(AFTER).await;
    };
    let mut guests = JoinSet::new();
    let doorman = async {
        while let Some(incoming) = net.endpoint.accept().await {
            while guests.try_join_next().is_some() {}
            if guests.len() < MOST_GUESTS { guests.spawn(door.clone().meet(incoming)); } else { incoming.refuse(); }
        }
    };
    select! { () = end => {} () = doorman => {} _ = stop.wait_for(|stop| *stop) => {} }
    door.end();
    net.endpoint.close().await;
}

/// The controller's side: finds the device that shows the code and exchanges the cards.
pub(crate) async fn enter(net: &Net, mut me: Card, code: &str) -> Result<Card, PairError> {
    let code = read(code).ok_or(PairError::WrongCode)?;
    me.id = net.endpoint.id().to_string();
    let keys = Keys::of(code).await.map_err(|_| PairError::NotFound)?;
    let host = keys.pair.public();
    let end = Instant::now() + SEARCH;
    for unknown in 1.. {
        let address = net.address(host);
        match timeout_at(end, net.endpoint.connect(address, PAIR_ALPN)).await {
            Ok(Ok(conn)) => {
                if let Ok(Some(card)) = timeout(TALK, greet(&conn, &me, &keys)).await {
                    conn.close(VarInt::from_u32(0), DONE);
                    return Ok(card);
                }
                match conn.close_reason() {
                    Some(ConnectionError::ApplicationClosed(end)) if end.reason == WRONG => return Err(PairError::WrongCode),
                    Some(ConnectionError::ApplicationClosed(end)) if end.reason == EXPIRED => return Err(PairError::Expired),
                    _ => {}
                }
            }
            Ok(Err(_)) if unknown < UNKNOWN => {}
            _ => break,
        }
        sleep(AGAIN).await;
    }
    Err(PairError::NotFound)
}

async fn greet(conn: &Connection, me: &Card, keys: &Keys) -> Option<Card> {
    let controller = me.id.parse().ok()?;
    let (mut out, back) = conn.open_bi().await.ok()?;
    let greeting = Greeting { card: me.clone(), proof: keys.proof("controller", controller, conn.remote_id()).into() };
    out.write_all(&frame(&greeting, MAX_GREETING).ok()?).await.ok()?;
    let answer = Reader::new(Source::Stream(back)).next(4, MAX_GREETING).await.ok()??;
    let Greeting { mut card, proof } = parse(&answer[4..])?;
    let host: EndpointId = card.id.parse().ok()?;
    card.id = host.to_string();
    (blake3::Hash::from(proof) == keys.proof("host", controller, host)).then_some(card)
}

pub(crate) fn random() -> Result<String> {
    let mut bytes = [0; LENGTH];
    getrandom::fill(&mut bytes).map_err(anyhow::Error::msg).context("no random numbers")?;
    Ok(bytes.iter().map(|byte| LETTERS[*byte as usize % LETTERS.len()] as char).collect())
}

/// The code in what a person has typed or a camera has read.
pub(crate) fn read(text: &str) -> Option<String> {
    let text = text.trim();
    let text = match text.get(..PICTURE.len()) { Some(start) if start.eq_ignore_ascii_case(PICTURE) => &text[PICTURE.len()..], _ => text };
    // Keyboards of phones replace the dash by a longer one, so everything that is neither letter nor digit is left out.
    let code: String = text.chars().filter(|c| c.is_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    (code.len() == LENGTH && code.bytes().all(|letter| LETTERS.contains(&letter))).then_some(code)
}
