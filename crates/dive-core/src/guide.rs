//! The controlling side: the other devices, the open connection, the voice, and what the interface is told.
//!
//! One task owns all of this and never waits for anything long. Whatever takes time runs beside it and reports back.

use std::{collections::BTreeMap, mem::discriminant, sync::Arc, time::{Duration, Instant}};

use dive_link::{Link, PairError, Path, Session};
use dive_proto::{Blind, Card, Deed, Effect, Input, MAX_MESSAGE, Mode, Part, Phase, Quick, Remember, ToController, ToHost, Trouble, Undo, VERSION};
use dive_voice::{Provider, Voice, VoiceName};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::{sync::{Notify, mpsc::{Receiver, UnboundedReceiver, UnboundedSender, channel, unbounded_channel}, watch}, task::{AbortHandle, JoinHandle, JoinSet}};

use crate::{Sink, host, keys, local, pictures::{Pictures, Writer}, store::{Device, Guest, Past, Settings, Store, now}, words::{self, Said}};

/// How long a request waits for the connection. After that nobody expects it any more, and it must not begin by itself.
const PATIENCE: Duration = Duration::from_secs(20);
/// A dead line is noticed long before this. What was said earlier on a line that still lives has arrived.
const SURE: Duration = Duration::from_secs(15);
/// In bytes. A longer text does not fit into one message, and nobody means it as a request.
const LONGEST: usize = MAX_MESSAGE / 2;

pub enum In {
    Command(Value),
    Again(Sink),
    /// The program ends. It waits until this is dropped, but not for long.
    End(std::sync::mpsc::Sender<()>),
    Linked(Link),
    /// From the connection with this number.
    Link(u64, News),
    /// From the voice with this number.
    Voice(u64, dive_voice::Event),
    /// From the program in the background. `Err` when it does not run, with the command that it has missed.
    Host(Result<Value, Option<Value>>),
    Keys(BTreeMap<String, (String, &'static str)>),
    Stored { provider: String, kept: Option<&'static str> },
    Checked { provider: String, state: &'static str, detail: String },
    Voices(Provider, Result<Vec<VoiceName>, dive_voice::Trouble>),
    Paired(Result<Card, PairError>),
}

pub enum News {
    Up(UnboundedSender<ToHost>, Session),
    Said(ToController),
    Pointer(f32, f32),
    Path(Path),
    /// Its number here, its size, and its number on the computer.
    Picture(u32, u32, u32, u32),
    /// The pictures cannot be unpacked without a new beginning.
    Blind,
    Down(String),
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Command {
    Settings(Map<String, Value>),
    Key { provider: String, value: String },
    CheckKey { provider: String },
    Voices { provider: Provider },
    Pair { code: String },
    Rename { id: String, name: String },
    Forget { id: String },
    Open { id: String, #[serde(default)] look: bool },
    Leave,
    View { on: bool, #[serde(default)] w: u32, #[serde(default)] h: u32, #[serde(default)] fps: u8 },
    Ask { text: String },
    Soon,
    Speak { text: String },
    Stop,
    Resume,
    Answer { id: u64, yes: bool, #[serde(default)] session: bool },
    /// How much the model may do on a device on its own.
    Mode { id: String, mode: Mode },
    Listen { on: bool },
    Talk { down: bool },
    Hush,
    Hand(Input),
    History { id: String, before: Option<u64>, count: usize },
    /// What the open computer remembers.
    Memory { what: Remember, n: Option<u64>, text: Option<String>, on: Option<bool> },
    Network,
    /// `host`, `invite` and `guest` belong to the program in the background.
    #[serde(other)]
    Other,
}

/// A key as the interface sees it, without the key itself.
#[derive(Clone, Default)]
struct KeyState { value: String, state: &'static str, detail: String, kept: &'static str }

/// A sentence that was sent before it was certain.
struct Early { turn: u64, id: u64, text: String }

/// A question that waits for the user.
#[derive(Clone, Copy)]
struct Asked {
    id: u64,
    since: Instant,
    /// What the step does, and whether that is for good.
    about: (Option<Effect>, bool),
    /// "Yes, always" is possible.
    session: bool,
    /// So much is at stake that a voice is not enough.
    touch: bool,
}

struct Record {
    past: Past,
    message: ToHost,
    since: Instant,
    heard: bool,
    aloud: bool,
    /// Its end is no surprise: the user has stopped it, or it has switched the computer off.
    ending: bool,
    /// The line broke while it ran, so nobody here knows when it was over.
    cut: bool,
    /// The user wants everything until now to be forgotten, so it does not come into the history.
    forgotten: bool,
}

impl Record {
    /// It is over now.
    fn ends(&mut self) { if !self.cut { self.past.took = self.since.elapsed().as_secs_f32().round().max(1.0) as u32; } }

    /// The first clock stands still while a phone sleeps, the second one can be set back.
    fn is_late(&self) -> bool { !self.heard && (self.since.elapsed() >= PATIENCE || now().saturating_sub(self.past.at) >= PATIENCE.as_millis() as u64) }
}

/// The device that is open.
struct Open {
    id: String,
    number: u64,
    /// When the user has opened it, or has last asked it for something.
    wanted: u64,
    /// The user has not turned to it yet, its picture is only shown among others.
    look: bool,
    dial: AbortHandle,
    wake: Arc<Notify>,
    state: &'static str,
    mode: Mode,
    line: Option<(UnboundedSender<ToHost>, Session)>,
    path: Path,
    epoch: u64,
    seen: u64,
    machine: Option<Value>,
    /// Orders that may have been lost, because a line can be dead for seconds before anybody knows. They are given again on the next one.
    orders: Vec<(Instant, ToHost)>,
    /// Requests that are not finished, by their number.
    records: BTreeMap<u64, Record>,
    running: u64,
    question: Option<Asked>,
    /// The question as the interface was told it, until it is answered.
    confirm: Option<Value>,
    /// The parts of a longer request.
    parts: Vec<Part>,
    /// The interface shows what this computer remembers.
    remembers: bool,
    /// It has carried out an order to switch itself off.
    leaving: Option<Instant>,
    /// The answer that is being written, and whether the user has cut it off.
    utterance: Option<(u64, bool)>,
    /// The newest picture that has come, and why there are none after the one with this number.
    shown: u32,
    blind: Option<(u32, Blind)>,
    moves: u32,
    held: bool,
    renewed: Option<Instant>,
}

/// Whether the program in the background had to make room for the one that came with this window.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Renewal { None, Ending, Done }

struct Guide {
    to: UnboundedSender<In>,
    out: Sink,
    store: Store,
    me: Card,
    settings: Settings,
    keys: BTreeMap<String, KeyState>,
    /// The store has said which keys there are.
    keys_read: bool,
    /// Keys on their way to the store, one after the other.
    to_store: UnboundedSender<(String, String)>,
    devices: Vec<Device>,
    /// The last word of the program in the background about itself.
    host: Value,
    guests: Vec<Guest>,
    background: Option<local::Client>,
    renewal: Renewal,
    /// Nothing until the network has started.
    link: watch::Sender<Option<Link>>,
    pictures: Arc<Pictures>,
    view: Option<(u32, u32, u8)>,
    open: Option<Open>,
    /// What had to end on a device that was closed before that was certain. A task can still wait there, and it goes on when the device is opened again.
    unsaid: BTreeMap<String, Vec<(Instant, ToHost)>>,
    pairing: Option<AbortHandle>,
    voice: Option<Voice>,
    /// How many voices have ended. What one of them has still understood was not meant for the device that is open now.
    voices: u64,
    listening: bool,
    /// Whether it is open now, whatever was wanted.
    microphone: bool,
    speaking_since: Instant,
    early: Option<Early>,
    /// The sentence that is being spoken, from its first word on.
    turn: Option<u64>,
    /// This sentence was a stop and has been carried out, or was stopped by a finger. Only the first can still turn out to be the beginning of something else.
    stopped: Option<(u64, bool)>,
    phase: Phase,
    numbers: u64,
    /// Lies over everything that comes into the history.
    veil: dive_brain::Veil,
}

pub async fn run(store: Store, name: String, os: String, out: Sink, pictures: Arc<Pictures>, to: UnboundedSender<In>, mut inbox: UnboundedReceiver<In>) {
    let mut settings: Settings = store.load("settings.json");
    if settings.name.is_empty() { settings.name = name; let _ = store.save("settings.json", &settings); }
    let checked: BTreeMap<String, (String, String)> = store.load("checked.json");
    let keys = keys::PROVIDERS.into_iter().map(|p| {
        let (state, detail) = checked.get(p).cloned().unwrap_or_default();
        (p.to_string(), KeyState { state: known_state(&state), detail, ..Default::default() })
    }).collect();
    let me = Card { id: String::new(), name: settings.name.clone(), os };
    let (to_store, waiting) = unbounded_channel();
    tokio::spawn(store_keys(store.clone(), waiting, to.clone()));
    let mut guide = Guide {
        devices: store.load("devices.json"), guests: store.load("guests.json"), host: Value::Null, to, out, store, me, settings, keys, keys_read: false, to_store, background: None, renewal: Renewal::None, link: watch::channel(None).0, pictures, view: None, open: None, unsaid: BTreeMap::new(),
        pairing: None, voice: None, voices: 0, listening: false, microphone: false, speaking_since: Instant::now(), early: None, turn: None, stopped: None, phase: Phase::Idle, numbers: 0, veil: Default::default(),
    };
    guide.begin();
    let mut second = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            m = inbox.recv() => match m { Some(m) => guide.take(m), None => return },
            _ = second.tick() => guide.tick(),
        }
    }
}

fn known_state(s: &str) -> &'static str { ["good", "refused", "no_credit", "offline"].into_iter().find(|k| *k == s).unwrap_or("none") }

fn provider_name(p: Provider) -> String { serde_json::to_value(p).ok().and_then(|v| v.as_str().map(Into::into)).unwrap_or_default() }

/// Another address for a service, for tests.
fn other_address(provider: &str) -> Option<String> { std::env::var(format!("{}_BASE_URL", if provider == "claude" { "ANTHROPIC".into() } else { provider.to_uppercase() })).ok() }

impl Guide {
    fn begin(&mut self) {
        let (to, key) = (self.to.clone(), self.store.path("device.key"));
        tokio::spawn(async move { let _ = to.send(In::Linked(crate::network(key).await)); });
        if self.me.os != "android" && local::program().is_some() {
            let to = self.to.clone();
            let background = local::Client::start(self.store.dir().into(), move |v| { let _ = to.send(In::Host(v)); });
            // It should run and does not, for example because it was ended by hand.
            if self.store.load::<Value>("host.json")["on"].as_bool() == Some(true) { background.send(json!({ "do": "host", "on": true })); }
            self.background = Some(background);
        }
        self.host = self.no_host();
        self.ready();
    }

    fn take(&mut self, m: In) {
        match m {
            In::Command(c) => match serde_json::from_value::<Command>(c.clone()) { Ok(Command::Other) | Err(_) => self.background(c), Ok(known) => self.command(known, c) },
            In::Again(out) => { self.out = out; self.ready(); self.tell_open(); }
            In::End(done) => {
                let (goodbye, link) = (self.leave(), self.link.borrow().clone());
                tokio::spawn(async move {
                    if let Some(g) = goodbye { let _ = g.await; }
                    if let Some(l) = link { l.close().await; }
                    drop(done);
                });
            }
            In::Linked(link) => { self.me.id = link.id(); self.link.send_replace(Some(link)); }
            In::Link(n, news) => if self.open.as_ref().is_some_and(|o| o.number == n) { self.news(news); },
            In::Voice(n, e) => if n == self.voices { self.heard(e); },
            In::Host(Ok(v)) => match v["on"].as_str() {
                Some("guests") => { self.guests = serde_json::from_value(v["list"].clone()).unwrap_or_default(); self.tell(v); }
                Some("host") => {
                    self.renew(&v);
                    self.host = v.clone();
                    self.tell(v);
                }
                _ => self.tell(v),
            },
            In::Host(Err(missed)) => {
                if let (Renewal::Ending, Some(b)) = (self.renewal, &self.background) { b.send(json!({ "do": "host", "on": true })); self.renewal = Renewal::Done; }
                if let Some(c) = missed { self.change_guests(&c); }
                // Also when nothing is new, because the interface shows at once what the user has switched.
                self.host = self.no_host();
                self.tell(self.host.clone());
            }
            In::Keys(found) => {
                self.keys_read = true;
                for (p, (value, kept)) in found { if let Some(k) = self.keys.get_mut(&p).filter(|k| k.value.is_empty()) { (k.value, k.kept) = (value, kept); } }
                for p in keys::PROVIDERS {
                    let k = &self.keys[p];
                    if k.value.is_empty() && k.state != "none" { self.key_is(p, "none", ""); }
                    // Only now it is known where it lies.
                    else if k.state != "none" { self.tell_key(p); }
                    if !k_empty(&self.keys, p) && self.keys[p].state == "none" { self.check(p); }
                }
                self.keys_changed();
            }
            In::Stored { provider, kept } => {
                if let Some(k) = self.keys.get_mut(&provider) { k.kept = kept.unwrap_or(""); }
                if kept.is_none() { self.trouble("key", "not_stored", ""); }
                self.tell_key(&provider);
            }
            In::Checked { provider, state, detail } => self.key_is(&provider, state, &detail),
            In::Voices(p, Ok(list)) => self.tell(json!({ "on": "voices", "provider": p, "list": list })),
            In::Voices(p, Err(t)) => { self.tell(json!({ "on": "voices", "provider": p, "list": [] })); self.voice_trouble("voice", t, ""); }
            In::Paired(result) => {
                self.pairing = None;
                match result {
                    Ok(card) => {
                        // Pairing again does not make a device more trusted.
                        let mode = self.devices.iter().find(|d| d.id == card.id).map(|d| d.mode).unwrap_or_default();
                        let device = Device { id: card.id, name: card.name, os: card.os, seen: now(), mode };
                        self.devices.retain(|d| d.id != device.id);
                        self.devices.push(device.clone());
                        self.devices_changed();
                        self.tell(json!({ "on": "paired", "side": "controls", "device": device }));
                    }
                    Err(e) => self.trouble("pair", match e { PairError::WrongCode => "wrong_code", PairError::Expired => "expired", PairError::NotFound => "not_found" }, ""),
                }
            }
        }
    }

    fn tick(&mut self) {
        let Some(o) = &mut self.open else { return };
        if o.line.is_some() { o.orders.retain(|(given, _)| given.elapsed() < SURE); } else { self.give_up(); }
    }

    /// Drops the requests that have waited too long. The computer may have got one of them without this side knowing, so it is told as well.
    fn give_up(&mut self) {
        let Some(o) = &mut self.open else { return };
        let late: Vec<(u64, Record)> = o.records.extract_if(.., |_, r| r.is_late()).collect();
        if late.is_empty() { return; }
        o.orders.extend(late.iter().map(|(id, _)| (Instant::now(), ToHost::Drop { id: *id })));
        let asked: Vec<String> = late.into_iter().map(|(_, r)| r.past.asked).collect();
        self.trouble("link", "network", &asked.join("\n"));
    }

    // What the interface is told.

    fn tell(&self, v: Value) { (self.out)(v.to_string()); }

    fn trouble(&self, place: &str, what: &str, detail: &str) { self.tell(json!({ "on": "trouble", "where": place, "what": what, "detail": detail })); }

    fn ready(&self) {
        let keys: Vec<Value> = self.keys.keys().map(|p| self.key_event(p)).collect();
        self.tell(json!({ "on": "ready", "me": self.me, "settings": self.settings, "keys": keys, "devices": self.devices, "guests": self.guests, "host": self.host }));
    }

    /// Everything about the open device again, for a new interface.
    fn tell_open(&self) {
        let Some(o) = &self.open else { return };
        self.tell_link();
        self.tell_mode(None);
        if let Some(m) = &o.machine { self.tell(m.clone()); }
        if o.blind.is_some() { self.tell_sight(); }
        self.tell(json!({ "on": "phase", "phase": self.phase }));
        for (id, r) in o.records.iter().filter(|(_, r)| !r.heard) { self.tell_asked(*id, &r.past.asked); }
        self.tell(json!({ "on": "job", "parts": o.parts }));
        if let Some(q) = &o.confirm { self.tell(q.clone()); }
        if let Some(v) = &self.voice { v.listen(self.listening); }
    }

    fn tell_sight(&self) { if let Some(o) = &self.open { self.tell(json!({ "on": "sight", "id": o.id, "why": o.blind.map_or(json!(""), |(_, why)| json!(why)) })); } }

    fn tell_link(&self) { if let Some(o) = &self.open { self.tell(json!({ "on": "link", "id": o.id, "state": o.state, "ms": o.path.round_trip_ms })); } }

    /// `wanted` is a freer mode that somebody has asked for aloud. It takes a finger on the screen.
    fn tell_mode(&self, wanted: Option<Mode>) { if let Some(o) = &self.open { self.tell(json!({ "on": "mode", "id": o.id, "mode": o.mode, "wanted": wanted })); } }

    /// A sentence has become a request and is on its way. Others were only a yes, a stop or another mode.
    fn tell_asked(&self, id: u64, text: &str) { self.tell(json!({ "on": "asked", "id": id, "text": text })); }

    fn no_host(&self) -> Value {
        let kept: Value = self.store.load("host.json");
        let possible = self.background.is_some();
        json!({ "on": "host", "active": false, "awake": kept["awake"].as_bool().unwrap_or(true), "possible": possible, "reason": if possible { "" } else { "not_supported" }, "guest": null })
    }

    // Settings, keys and devices.

    fn command(&mut self, c: Command, raw: Value) {
        match c {
            Command::Settings(part) => self.change(&Value::Object(part)),
            Command::Key { provider, value } => self.set_key(provider, value.trim().into()),
            Command::CheckKey { provider } => self.check(&provider),
            Command::Voices { provider } => {
                let (to, name) = (self.to.clone(), provider_name(provider));
                let key = self.keys.get(&name).map(|k| k.value.clone()).unwrap_or_default();
                tokio::spawn(async move { let _ = to.send(In::Voices(provider, dive_voice::voices(provider, &key, other_address(&name).as_deref()).await)); });
            }
            Command::Pair { code } => {
                let Some(link) = self.link.borrow().clone() else { return self.trouble("pair", "network", "") };
                if let Some(old) = self.pairing.take() { old.abort(); }
                let (to, me) = (self.to.clone(), self.me.clone());
                self.pairing = Some(tokio::spawn(async move { let _ = to.send(In::Paired(link.enter(me, &code).await)); }).abort_handle());
            }
            Command::Rename { id, name } => {
                let name: String = name.trim().chars().take(60).collect();
                match self.devices.iter_mut().find(|d| d.id == id) { Some(d) if !name.is_empty() => { d.name = name; self.devices_changed(); } Some(_) => {} None => self.background(raw) }
            }
            Command::Forget { id } => {
                if self.open.as_ref().is_some_and(|o| o.id == id) { self.leave(); }
                if self.devices.iter().any(|d| d.id == id) { self.devices.retain(|d| d.id != id); self.store.forget(&id); self.devices_changed(); }
                if self.guests.iter().any(|g| g.id == id) { self.background(raw); }
            }
            Command::Open { id, look } => self.open(&id, look),
            Command::Leave => { self.leave(); }
            // Nobody there listens to this device, and an open microphone would be a trap.
            Command::Ask { .. } | Command::Listen { on: true } | Command::Talk { .. } if self.watches() => self.tell(json!({ "on": "listening", "open": false, "speech": false })),
            Command::View { on, w, h, fps } => { self.view = (on && w > 0 && h > 0).then_some((w, h, fps.max(1))); let m = self.view_message(); self.send(m); }
            Command::Ask { text } => self.request(&text, false, None),
            Command::Soon => self.send(ToHost::Soon),
            Command::Speak { text } => if self.aloud() { self.numbers += 1; let id = self.numbers; if let Some(v) = self.voice() { v.say(id, &text, true); } },
            Command::Stop => self.stop(),
            Command::Resume => self.send(ToHost::Resume),
            Command::Answer { id, yes, session } => self.answer(id, yes, session),
            Command::Mode { id, mode } => self.set_mode(&id, mode),
            Command::Listen { on } => { self.listening = on; if on || self.voice.is_some() { if let Some(v) = self.voice() { v.listen(on); } } }
            Command::Talk { down } => {
                // The ear can miss a short word, the button does not.
                if down { self.speaking_since = Instant::now(); }
                if let Some(v) = self.voice() { v.talk(down); }
            }
            Command::Hush => self.hush(),
            Command::Hand(input) => self.hand(input),
            Command::History { id, before, count } => { let list = self.store.history(&id, before, count.min(200)); self.tell(json!({ "on": "history", "id": id, "list": list })); }
            // Nobody waits for an answer that cannot come. Who may only watch gets none.
            Command::Memory { .. } if self.watches() => {}
            Command::Memory { what, n, text, on } => match self.open.as_mut().filter(|o| o.line.is_some()) {
                Some(o) => { o.remembers = true; self.send(ToHost::Memory { what, n, text, on }); }
                None => self.trouble("link", "network", ""),
            },
            Command::Network => {
                if let Some(link) = self.link.borrow().clone() { tokio::spawn(async move { link.network_changed().await }); }
                if let Some(o) = &self.open { o.wake.notify_one(); }
            }
            Command::Other => {}
        }
    }

    /// After an update the old program still runs in the background. It is replaced, at most once.
    fn renew(&mut self, host: &Value) {
        let Some(b) = self.background.as_ref().filter(|_| self.renewal == Renewal::None && host["version"] != crate::VERSION) else { return };
        b.send(json!({ "do": "end" }));
        self.renewal = if host["active"].as_bool() == Some(true) { Renewal::Ending } else { Renewal::Done };
    }

    /// Commands for the program in the background. What it misses comes back.
    fn background(&mut self, c: Value) { match &self.background { Some(b) => b.send(c), None => self.change_guests(&c) } }

    /// The list of guests can also be changed while that program does not run. While it does, it would write its own list over this one.
    fn change_guests(&mut self, c: &Value) {
        if !host::change_guests(&mut self.guests, c) { return; }
        let _ = self.store.save("guests.json", &self.guests);
        self.tell(json!({ "on": "guests", "list": self.guests }));
    }

    fn change(&mut self, part: &Value) {
        let old = self.settings.clone();
        // A setting that makes no sense leaves everything as it was, and the interface sees that.
        if let Ok(new) = self.settings.with(part) { self.settings = new; }
        let _ = self.store.save("settings.json", &self.settings);
        self.tell(json!({ "on": "settings", "settings": self.settings }));
        let new = &self.settings;
        self.me.name = new.name.clone();
        let (voice, brain, picture) = (old.voice != new.voice, (&old.model, &old.effort, old.limit_usd) != (&new.model, &new.effort, new.limit_usd), old.picture != new.picture);
        if voice { self.voice_changed(); }
        if brain { self.send_keys(); }
        if picture { let m = self.view_message(); self.send(m); }
    }

    fn key_event(&self, provider: &str) -> Value {
        let k = &self.keys[provider];
        json!({ "on": "key", "provider": provider, "state": k.state, "detail": k.detail, "kept": k.kept })
    }

    fn tell_key(&self, provider: &str) { if self.keys.contains_key(provider) { self.tell(self.key_event(provider)); } }

    fn key_is(&mut self, provider: &str, state: &'static str, detail: &str) {
        let Some(k) = self.keys.get_mut(provider) else { return };
        // The answer to a check of a key that has been removed meanwhile.
        if k.value.is_empty() && state != "none" { return; }
        (k.state, k.detail) = (state, detail.chars().take(200).collect());
        let checked: BTreeMap<&String, (&str, &String)> = self.keys.iter().filter(|(_, k)| k.state != "none" && k.state != "checking").map(|(p, k)| (p, (k.state, &k.detail))).collect();
        let _ = self.store.save("checked.json", &checked);
        self.tell_key(provider);
    }

    fn set_key(&mut self, provider: String, value: String) {
        let Some(k) = self.keys.get_mut(&provider) else { return };
        k.value = value.clone();
        let empty = value.is_empty();
        let _ = self.to_store.send((provider.clone(), value));
        if empty { self.key_is(&provider, "none", ""); } else { self.check(&provider); }
        self.keys_changed();
    }

    fn check(&mut self, provider: &str) {
        let Some(key) = self.keys.get(provider).map(|k| k.value.clone()) else { return };
        if key.is_empty() { return self.key_is(provider, "none", ""); }
        self.key_is(provider, "checking", "");
        let (to, provider) = (self.to.clone(), provider.to_string());
        tokio::spawn(async move {
            let other = other_address(&provider);
            let (state, detail) = match serde_json::from_value::<Provider>(json!(provider)) {
                Ok(p) => match dive_voice::check(p, &key, other.as_deref()).await {
                    Ok(()) => ("good", String::new()),
                    Err(dive_voice::Trouble::KeyRefused | dive_voice::Trouble::NoKey) => ("refused", String::new()),
                    Err(dive_voice::Trouble::NoCredit) => ("no_credit", String::new()),
                    Err(_) => ("offline", String::new()),
                },
                Err(_) => match dive_brain::check(&key, other.as_deref()).await {
                    Ok(()) => ("good", String::new()),
                    Err(f) => (match f.what { Trouble::KeyRefused | Trouble::NoKey => "refused", Trouble::NoCredit => "no_credit", _ => "offline" }, f.to_string()),
                },
            };
            let _ = to.send(In::Checked { provider, state, detail });
        });
    }

    fn keys_changed(&mut self) {
        self.voice_changed();
        self.send_keys();
    }

    fn send_keys(&mut self) { if let Some(m) = self.keys_message() { self.send(m); } }

    /// "No key" ends the task that the computer still works on, so that is only said when it is certain.
    fn keys_message(&self) -> Option<ToHost> {
        let claude = Some(self.keys["claude"].value.clone()).filter(|k| !k.is_empty());
        (self.keys_read || claude.is_some()).then(|| ToHost::Keys { claude, model: self.settings.model.clone(), effort: self.settings.effort.clone(), limit_usd: self.settings.limit_usd })
    }

    fn devices_changed(&mut self) {
        let _ = self.store.save("devices.json", &self.devices);
        self.tell(json!({ "on": "devices", "list": self.devices }));
    }

    /// Full access is not remembered and ends with the connection.
    fn set_mode(&mut self, id: &str, mode: Mode) {
        let Some(d) = self.devices.iter_mut().find(|d| d.id == id) else { return self.trouble("link", "not_found", "") };
        if mode != Mode::Full && d.mode != mode { d.mode = mode; self.devices_changed(); }
        let Some(o) = self.open.as_mut().filter(|o| o.id == id) else { return };
        o.mode = mode;
        self.send(ToHost::Mode { mode });
        self.tell_mode(None);
    }

    // The connection.

    fn open(&mut self, id: &str, look: bool) {
        if let Some(o) = self.open.as_mut().filter(|o| o.id == id && !matches!(o.state, "closed" | "refused")) {
            if !look { o.wanted = now(); }
            o.wake.notify_one();
            if !look { self.turn(); }
            return self.tell_open();
        }
        // Another device has taken over, and the user wants to be back. What was asked for in between is why.
        let records = self.open.as_mut().filter(|o| o.id == id).map(|o| o.records.extract_if(.., |_, r| !r.heard).collect()).unwrap_or_default();
        if self.open.is_some() { self.leave(); }
        let Some(mode) = self.devices.iter().find(|d| d.id == id).map(|d| d.mode) else { return self.trouble("link", "not_found", "") };
        let (number, wake) = (self.next_id(), Arc::new(Notify::new()));
        let dial = tokio::spawn(stay_connected(self.link.subscribe(), id.into(), number, self.to.clone(), self.pictures.clone(), wake.clone())).abort_handle();
        self.open = Some(Open {
            id: id.into(), number, wanted: now(), look, dial, wake, state: "connecting", mode, line: None, path: Path::default(), epoch: 0, seen: 0, machine: None, orders: self.unsaid.remove(id).unwrap_or_default(), records, running: 0,
            question: None, confirm: None, parts: Vec::new(), remembers: false, leaving: None, utterance: None, shown: 0, blind: None, moves: 0, held: false, renewed: None,
        });
        self.phase = Phase::Idle;
        self.tell_link();
        self.tell_mode(None);
        self.tell(json!({ "on": "job", "parts": [] }));
    }

    /// The user has turned to the computer that he only looked at until now. It hears what every other opening begins with.
    fn turn(&mut self) {
        let Some(o) = self.open.as_mut().filter(|o| o.look) else { return };
        (o.look, o.wanted) = (false, now());
        let mode = o.mode;
        self.send(ToHost::Mode { mode });
        self.send_keys();
    }

    /// What is returned ends when the last word is on its way.
    fn leave(&mut self) -> Option<JoinHandle<()>> {
        self.let_go();
        self.finish(|_, _| true);
        let o = self.open.take()?;
        o.dial.abort();
        let ends: Vec<_> = o.orders.iter().filter(|(_, m)| matches!(m, ToHost::Stop | ToHost::Drop { .. })).cloned().collect();
        if !ends.is_empty() { self.unsaid.insert(o.id.clone(), ends); }
        // The part that carries the messages ends with the dialer, so what was ordered last is said once more.
        let goodbye = o.line.map(|(_, session)| tokio::spawn(async move { for (_, m) in o.orders { let _ = session.send(&m).await; } session.close("left"); }));
        self.pictures.clear();
        self.tell(json!({ "on": "link", "id": o.id, "state": "closed", "ms": 0 }));
        goodbye
    }

    /// To the open device. Orders and requests are kept until they have surely arrived, everything else is only useful at once.
    fn send(&mut self, m: ToHost) {
        if self.open.as_ref().is_some_and(|o| o.look) {
            match m {
                ToHost::View { .. } | ToHost::Got { .. } | ToHost::Stop | ToHost::Drop { .. } | ToHost::Memory { what: Remember::List, .. } => {}
                // The computer only gets them, and makes the model ready with them, when somebody wants something from it.
                ToHost::Keys { .. } | ToHost::Mode { .. } => return,
                _ => self.turn(),
            }
        }
        let Some(o) = &mut self.open else { return };
        let order = matches!(m, ToHost::Stop | ToHost::Resume | ToHost::Answer { .. });
        // Of two orders of the same kind the later one counts.
        if order { o.orders.retain(|(_, old)| discriminant(old) != discriminant(&m)); o.orders.push((Instant::now(), m.clone())); }
        match &o.line {
            Some((line, _)) => { let _ = line.send(m); }
            None => if order || matches!(m, ToHost::Ask { .. }) { o.wake.notify_one(); },
        }
    }

    /// Takes requests that are over off the list and puts them into the history.
    fn finish(&mut self, which: impl Fn(u64, &Record) -> bool) -> Vec<Record> {
        let Some(o) = &mut self.open else { return Vec::new() };
        let over: Vec<Record> = o.records.extract_if(.., |id, r| which(*id, r)).map(|(_, r)| r).collect();
        for p in over.iter().filter(|r| r.heard && !r.forgotten).map(|r| &r.past) {
            let past = self.veil.whole(|v| Past { asked: v.over(&p.asked), said: v.over(&p.said), did: p.did.iter().map(|d| v.value(d)).collect(), ..p.clone() });
            let _ = self.store.remember(&o.id, &past);
        }
        over
    }

    /// Whether the open device lets this one only watch.
    fn watches(&self) -> bool { self.open.as_ref().and_then(|o| o.machine.as_ref()).is_some_and(|m| m["view_only"] == true) }

    /// These will have no result any more, and that comes as a surprise. Whoever may only watch now cannot try again either.
    fn broken_off(&self, over: Vec<Record>) {
        if self.watches() { return; }
        let asked: Vec<String> = over.into_iter().filter(|r| !r.ending).map(|r| r.past.asked).collect();
        if !asked.is_empty() { self.trouble("model", "broken_off", &asked.join("\n")); }
    }

    fn view_message(&self) -> ToHost {
        let Some((w, h, fps)) = self.view else { return ToHost::View { on: false, max_w: 0, max_h: 0, fps: 0 } };
        // Compressing and unpacking cost time and battery with every pixel, so only "sharp" goes beyond what is needed to read. The interface knows how large the picture
        // is on this screen, and asks for more when it shows only a part of it.
        let (size, most_w, most_h, most) = match self.settings.picture.as_str() {
            "saving" => (0.66, 960, 540, 15),
            "sharp" => (1.5, 3840, 2160, 60),
            _ => (1.0, 1920, 1080, 60),
        };
        ToHost::View { on: true, max_w: ((w as f32 * size) as u32).min(most_w), max_h: ((h as f32 * size) as u32).min(most_h), fps: fps.min(most) }
    }

    fn news(&mut self, news: News) {
        let Some(o) = &mut self.open else { return };
        match news {
            News::Up(line, session) => {
                self.give_up();
                let (keys, view) = (self.keys_message(), self.view_message());
                let Some(o) = &mut self.open else { return };
                // Before the first welcome nothing is counted, but the computer has to know that this is still the same opening, and how old it is: another device
                // may have been opened since then.
                let (epoch, seen) = match o.epoch { 0 => (now().saturating_sub(o.wanted), o.number), known => (known, o.seen) };
                let hello = ToHost::Hello { v: VERSION, name: self.me.name.clone(), os: self.me.os.clone(), epoch, seen, look: o.look };
                for (given, _) in &mut o.orders { *given = Instant::now(); }
                // Nothing here needs an answer first, so it all goes out at once. The user hears of the connection when the computer says welcome.
                // The keys let a task go on, so the orders come before them. The computer knows the requests that it has already.
                let asks = o.records.values().filter(|r| !r.heard).map(|r| &r.message);
                let (mode, keys) = if o.look { (None, None) } else { (Some(ToHost::Mode { mode: o.mode }), keys) };
                for m in [&hello].into_iter().chain(&mode).chain(o.orders.iter().map(|o| &o.1)).chain(&keys).chain([&view]).chain(asks) { let _ = line.send(m.clone()); }
                // A stop goes before the requests on this line, but on the next one it could hit them.
                if o.records.values().any(|r| !r.heard) { o.orders.retain(|(_, m)| *m != ToHost::Stop); }
                o.path = *session.path().borrow();
                (o.line, o.moves, o.held, o.leaving) = (Some((line, session)), 0, false, None);
                // The numbers begin anew. What was said about the old picture holds until there is a new one.
                (o.shown, o.blind) = (0, o.blind.map(|(_, why)| (0, why)));
            }
            News::Path(p) => {
                if o.line.is_none() { return; }
                if !matches!(o.state, "direct" | "relay") { o.path = p; return; }
                let state = way(p);
                let much = p.round_trip_ms.abs_diff(o.path.round_trip_ms) > 5 + o.path.round_trip_ms / 4;
                if state == o.state && !much { return; }
                (o.path, o.state) = (p, state);
                self.tell_link();
            }
            News::Pointer(x, y) => self.tell(json!({ "on": "pointer", "x": x, "y": y })),
            News::Picture(n, w, h, theirs) => {
                self.tell(json!({ "on": "picture", "n": n, "w": w, "h": h }));
                let Some(o) = &mut self.open else { return };
                o.shown = theirs;
                if o.blind.take_if(|(n, _)| theirs > *n).is_some() { self.tell_sight(); }
            }
            News::Blind => {
                if o.renewed.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) { return; }
                o.renewed = Some(Instant::now());
                let view = self.view_message();
                self.send(ToHost::View { on: false, max_w: 0, max_h: 0, fps: 0 });
                self.send(view);
            }
            News::Said(m) => self.said(m),
            News::Down(why) => {
                let was = o.line.take().is_some();
                for r in o.records.values_mut() { r.cut = true; }
                let over = is_final(&why);
                o.state = match why.as_str() {
                    "removed" | "refused" => "refused",
                    _ if over => "closed",
                    _ if o.leaving.is_some_and(|t| t.elapsed() < Duration::from_secs(180)) => "off",
                    _ => "lost",
                };
                if o.mode == Mode::Full { o.mode = self.devices.iter().find(|d| d.id == o.id).map(|d| d.mode).unwrap_or_default(); self.tell_mode(None); }
                if was { self.early = None; self.hush(); }
                if over { self.pictures.clear(); }
                self.tell_link();
                if was && let Some(t) = self.open.as_ref().and_then(|o| self.devices.iter_mut().find(|d| d.id == o.id)) { t.seen = now(); let _ = self.store.save("devices.json", &self.devices); }
            }
        }
    }

    fn said(&mut self, m: ToController) {
        let Some(o) = &mut self.open else { return };
        if m.lasts() { o.seen += 1; }
        match m {
            ToController::Welcome { name, os, w, h, view_only, epoch, .. } => {
                if epoch != o.epoch {
                    (o.epoch, o.seen, o.question, o.confirm, o.utterance, o.running) = (epoch, 0, None, None, None, 0);
                    // The computer tells it again when there still is one.
                    if !std::mem::take(&mut o.parts).is_empty() { self.tell(json!({ "on": "job", "parts": [] })); }
                }
                let Some(o) = &mut self.open else { return };
                let machine = json!({ "on": "machine", "name": name, "os": os, "w": w, "h": h, "view_only": view_only });
                (o.machine, o.state) = (Some(machine.clone()), way(o.path));
                let id = o.id.clone();
                if let Some(d) = self.devices.iter_mut().find(|d| d.id == id) { d.seen = now(); }
                self.devices_changed();
                self.tell_link();
                self.tell(machine);
                // It has not listened to what was asked before anybody here knew that.
                if view_only { self.let_go(); self.finish(|_, r| !r.heard); }
                // What has changed while the line was down was told to nobody.
                else if self.open.as_ref().is_some_and(|o| o.remembers) { self.send(ToHost::Memory { what: Remember::List, n: None, text: None, on: None }); }
            }
            // This can be the answer to an earlier line, so it does not say that the orders have arrived on this one.
            ToController::Heard { id } => if let Some(r) = o.records.get_mut(&id) { r.heard = true; },
            ToController::Taken { id, into } => if let Some(r) = o.records.remove(&id) && let Some(main) = o.records.get_mut(&into) {
                main.past.asked = format!("{}\n{}", main.past.asked, r.past.asked);
                main.aloud |= r.aloud;
            },
            ToController::State { id, phase } => {
                if id != 0 { o.running = id; }
                if phase != Phase::Paused { o.orders.retain(|(_, m)| *m != ToHost::Resume); }
                if matches!(phase, Phase::Done | Phase::Failed) && let Some(r) = o.records.get_mut(&id) { r.ends(); }
                // Idle comes only from a computer that knows nothing of these requests any more.
                let over = self.finish(|n, r| match phase { Phase::Done | Phase::Failed => n == id, Phase::Idle => r.heard, _ => false });
                self.phase = phase;
                self.tell(json!({ "on": "phase", "phase": phase }));
                if phase == Phase::Idle { self.broken_off(over); }
                // What this device has begun there before still waits for it.
                if !matches!(phase, Phase::Idle | Phase::Done | Phase::Failed) { self.turn(); }
            }
            ToController::Say { id, text, end } => {
                // The end of something that never began.
                if o.utterance.is_none() && text.is_empty() { return; }
                let (u, cut) = *o.utterance.get_or_insert_with(|| { self.numbers += 1; (self.numbers, false) });
                let mut aloud = self.listening;
                if let Some(r) = o.records.get_mut(&id) { r.past.said.push_str(&text); if end { r.past.said.push('\n'); } aloud |= r.aloud; }
                if end { o.utterance = None; }
                self.tell(json!({ "on": "say", "id": u, "text": text, "end": end }));
                if aloud && !cut && self.settings.voice.speak && let Some(v) = self.voice() { v.say(u, &text, end); }
            }
            // A picture can overtake the news that there was none.
            ToController::Blind { n, why } => if n >= o.shown {
                let old = o.blind.replace((n, why));
                if old.map(|(_, why)| why) != Some(why) { self.tell_sight(); }
            },
            ToController::Mark(mark) => { let mut v = json!(mark); v["on"] = "mark".into(); self.tell(v); }
            ToController::Did { id, deed, name, detail, ok, refused } => {
                let off = deed == Deed::Power && ok && name != "lock";
                if off { o.leaving = Some(Instant::now()); }
                if let Some(r) = o.records.get_mut(&id) { r.ending |= off; r.past.did.push(json!({ "deed": deed, "name": name, "ok": ok, "refused": refused })); }
                self.tell(json!({ "on": "did", "id": id, "deed": deed, "name": name, "detail": detail, "ok": ok, "refused": refused }));
            }
            ToController::Value { label, number, unit, part } => self.tell(json!({ "on": "value", "label": label, "number": number, "unit": unit, "part": part })),
            ToController::Confirm { id, question } => {
                let touch = question.critical || question.effect == Some(Effect::Pay) || question.tricked.is_some();
                o.question = Some(Asked { id, since: Instant::now(), about: (question.effect, question.undo == Some(Undo::Never)), session: question.session, touch });
                let mut v = json!(question);
                (v["on"], v["id"], v["touch"]) = ("confirm".into(), id.into(), touch.into());
                o.confirm = Some(v.clone());
                self.tell(v);
            }
            ToController::Settled { id, yes } => {
                if o.question.is_some_and(|q| q.id == id) { (o.question, o.confirm) = (None, None); }
                o.orders.retain(|(_, m)| !matches!(m, ToHost::Answer { id: n, .. } if *n == id));
                self.tell(json!({ "on": "settled", "id": id, "yes": yes }));
            }
            ToController::Cost { usd_task, usd_total, limit_usd } => {
                if let Some(r) = o.records.get_mut(&o.running) { r.past.usd = usd_task; }
                self.tell(json!({ "on": "cost", "usd_task": usd_task, "usd_total": usd_total, "limit_usd": limit_usd }));
            }
            ToController::Memory { on, notes, requests, since, refused } => {
                let v = json!({ "on": "memory", "id": o.id, "active": on, "notes": notes, "requests": requests, "since": since, "refused": refused });
                self.tell(v);
            }
            ToController::Forgotten => {
                for r in o.records.values_mut().filter(|r| r.heard) { r.forgotten = true; }
                let id = o.id.clone();
                self.store.forget(&id);
                self.tell(json!({ "on": "history", "id": id, "list": [] }));
            }
            ToController::Job { parts, .. } => {
                o.parts = parts.clone();
                self.tell(json!({ "on": "job", "parts": parts }));
            }
            ToController::Trouble { id, what, detail } => {
                if let Some(r) = o.records.get_mut(&id) { r.ends(); }
                match what { Trouble::KeyRefused => self.key_is("claude", "refused", ""), Trouble::NoCredit => self.key_is("claude", "no_credit", ""), _ => {} }
                // What waited behind it would fail in the same way, and the computer has dropped that as well.
                let all = matches!(what, Trouble::NoKey | Trouble::KeyRefused | Trouble::NoCredit | Trouble::Limit);
                self.finish(|n, r| n == id || all && r.heard);
                self.tell(json!({ "on": "trouble", "where": if what == Trouble::Machine { "host" } else { "model" }, "what": what, "detail": detail }));
            }
            ToController::Unknown => {}
        }
    }

    // What the user wants.

    /// A sentence of the user, typed or spoken. `early` is the same sentence as it was sent before it was certain.
    fn request(&mut self, text: &str, aloud: bool, early: Option<Early>) {
        let text = text.trim();
        let known = match self.meaning(text, aloud) {
            (Said::Stop, _) => { self.stop(); true }
            (Said::Yes | Said::Always, Some(q)) if q.touch && aloud => { self.tell(json!({ "on": "touch", "id": q.id })); true }
            (said @ (Said::Yes | Said::Always), Some(q)) => { self.answer(q.id, true, said == Said::Always && q.session); true }
            (Said::No, Some(q)) => { self.answer(q.id, false, false); true }
            (Said::Mode(mode), _) => { self.mode_said(mode, aloud); true }
            (Said::GoOn, None) if self.phase == Phase::Paused => { self.send(ToHost::Resume); true }
            _ => text.is_empty(),
        };
        let early = match early {
            Some(e) if !known && words::same(&e.text, text) => Some(e.id),
            Some(e) => { self.send(ToHost::Drop { id: e.id }); None }
            None => None,
        };
        if known { return; }
        if text.len() > LONGEST { return self.trouble("model", "too_long", ""); }
        let id = early.unwrap_or_else(|| self.next_id());
        let Some(o) = &mut self.open else { return self.trouble("link", "not_found", "") };
        o.wanted = now();
        let message = ToHost::Ask { id, text: text.into(), early: false };
        o.records.insert(id, Record { past: Past { at: now(), asked: text.into(), ..Default::default() }, message: message.clone(), since: Instant::now(), heard: false, aloud, ending: false, cut: false, forgotten: false });
        // Given again on the next line, an earlier stop could hit this one. What it was meant for is on the list by number.
        if o.line.is_some() { o.orders.retain(|(_, m)| *m != ToHost::Stop); }
        // As a whole also after a guess, because the computer can have dropped that one for a reason of its own.
        self.send(message);
        self.tell_asked(id, text);
    }

    /// What a sentence means now, and the question that it answers. That one was there before the user began to speak. What is typed never answers it:
    /// it can have been sent a moment before the question came, and whoever has his hands on the device has the two buttons.
    fn meaning(&self, text: &str, aloud: bool) -> (Said, Option<Asked>) {
        let question = self.open.as_ref().and_then(|o| o.question).filter(|q| aloud && self.speaking_since > q.since);
        (question.map_or_else(|| words::meaning(text), |q| words::reply(text, q.about.0, q.about.1)), question)
    }

    /// Grows over restarts of this program as well, because the host may still know the last ones.
    fn next_id(&mut self) -> u64 { self.numbers = (self.numbers + 1).max(now()); self.numbers }

    fn answer(&mut self, id: u64, yes: bool, session: bool) {
        if let Some(o) = &mut self.open { o.confirm.take_if(|q| q["id"] == id); }
        self.send(ToHost::Answer { id, yes, session });
    }

    /// A voice can only make it stricter, because nobody knows whose voice it is.
    fn mode_said(&mut self, mode: Mode, aloud: bool) {
        let Some((id, now)) = self.open.as_ref().map(|o| (o.id.clone(), o.mode)) else { return self.trouble("link", "not_found", "") };
        if aloud && mode > now { self.tell_mode(Some(mode)); } else { self.set_mode(&id, mode); }
    }

    fn stop(&mut self) {
        self.hush();
        // What is being said just now does not begin any more either.
        self.early = None;
        if let Some(turn) = self.turn { self.stopped = Some((turn, true)); }
        let Some(o) = &mut self.open else { return };
        let running = o.running;
        o.orders = o.records.keys().copied().filter(|id| *id != running).chain([running]).map(|id| (Instant::now(), ToHost::Drop { id })).collect();
        // What waited behind the running request will not come any more.
        o.records.retain(|id, r| { r.ending = true; *id == running });
        o.confirm = None;
        self.send(ToHost::Stop);
    }

    fn hand(&mut self, input: Input) {
        let Some(o) = &mut self.open else { return };
        let Some((line, session)) = &o.line else { return };
        match input {
            // The fast way may lose some, the next one makes up for it. While a button is held, every step counts.
            Input::Move { x, y } if !o.held => { o.moves += 1; session.send_quick(Quick::Move { n: o.moves, x, y }); }
            input => {
                match input { Input::Down { .. } => o.held = true, Input::Up { .. } => o.held = false, _ => {} }
                let _ = line.send(ToHost::Input(input));
            }
        }
    }

    // The voice.

    /// Whether a question may be asked aloud: while the microphone is open or after a spoken request.
    fn aloud(&self) -> bool { self.settings.voice.speak && (self.listening || self.open.as_ref().is_some_and(|o| o.records.get(&o.running).is_some_and(|r| r.aloud))) }

    fn voice_settings(&self) -> dive_voice::Settings {
        let v = &self.settings.voice;
        let name = provider_name(v.provider);
        dive_voice::Settings {
            provider: v.provider, key: self.keys.get(&name).map(|k| k.value.clone()).unwrap_or_default(), voice: v.ids.get(&name).cloned().unwrap_or_default(), language: v.language.clone(), speak: v.speak,
            input: v.input.clone(), output: v.output.clone(), base_url: other_address(&name),
        }
    }

    /// Started when it is needed for the first time.
    fn voice(&mut self) -> Option<&Voice> {
        if self.voice.is_none() {
            let (out, mut events) = unbounded_channel();
            #[cfg(not(test))]
            let voice = Voice::start(self.voice_settings(), out);
            // Tests open no microphone.
            #[cfg(test)]
            let voice = Voice::start_with(self.voice_settings(), out, Box::new(dive_voice::memory::Memory::new(16000)));
            match voice {
                Ok(v) => {
                    let (to, n) = (self.to.clone(), self.voices);
                    tokio::spawn(async move { while let Some(e) = events.recv().await { if to.send(In::Voice(n, e)).is_err() { return; } } });
                    self.voice = Some(v);
                }
                Err(e) => self.trouble("voice", "other", &format!("{e:#}")),
            }
        }
        self.voice.as_ref()
    }

    fn voice_changed(&mut self) { let s = self.voice_settings(); if let Some(v) = &self.voice { v.change(s); } }

    /// Closes the microphone, whatever was asked of it, and ends the voice. The next one counts its sentences from the beginning.
    fn let_go(&mut self) {
        (self.voices, self.listening, self.microphone, self.early, self.turn, self.stopped) = (self.voices + 1, false, false, None, None, None);
        if self.voice.take().is_some() { self.tell(json!({ "on": "listening", "open": false, "speech": false })); }
    }

    fn hush(&mut self) {
        if let Some(v) = &self.voice { v.hush(); }
        if let Some(u) = self.open.as_mut().and_then(|o| o.utterance.as_mut()) { u.1 = true; }
    }

    fn voice_trouble(&mut self, place: &str, what: dive_voice::Trouble, detail: &str) {
        let provider = provider_name(self.settings.voice.provider);
        match what { dive_voice::Trouble::KeyRefused => self.key_is(&provider, "refused", ""), dive_voice::Trouble::NoCredit => self.key_is(&provider, "no_credit", ""), _ => {} }
        self.tell(json!({ "on": "trouble", "where": place, "what": what, "detail": detail }));
    }

    fn heard(&mut self, e: dive_voice::Event) {
        use dive_voice::Event::*;
        match e {
            Listening(open) => { self.microphone = open; self.tell(json!({ "on": "listening", "open": open, "speech": false })); }
            Speech(on) => {
                // The voice waits by itself, and goes on when it was only a noise.
                if on { self.speaking_since = Instant::now(); self.send(ToHost::Soon); }
                // The end of a sentence can come after the microphone was closed.
                self.tell(json!({ "on": "listening", "open": self.microphone, "speech": on && self.microphone }));
            }
            Heard { turn, text, settled } => { self.turn = Some(turn); self.tell(json!({ "on": "heard", "text": text, "settled": settled, "final": false })); }
            Probably { turn, text } => {
                self.turn = Some(turn);
                if let Some(old) = self.early.take() { self.send(ToHost::Drop { id: old.id }); }
                match self.meaning(&text, true).0 {
                    _ if self.stopped == Some((turn, true)) => {}
                    Said::Stop => { self.stop(); self.stopped = Some((turn, false)); }
                    Said::Other if !text.trim().is_empty() && self.open.as_ref().is_some_and(|o| o.line.is_some()) => {
                        let id = self.next_id();
                        self.send(ToHost::Ask { id, text: text.trim().into(), early: true });
                        self.early = Some(Early { turn, id, text });
                    }
                    _ => {}
                }
            }
            Resumed { turn } => {
                if self.stopped == Some((turn, false)) { self.stopped = None; }
                if let Some(e) = self.early.take_if(|e| e.turn == turn) { self.send(ToHost::Drop { id: e.id }); }
            }
            Finished { turn, text } => {
                if !text.trim().is_empty() { self.tell(json!({ "on": "heard", "text": text, "settled": text.chars().count(), "final": true })); }
                let early = self.early.take_if(|e| e.turn == turn);
                self.turn = None;
                if self.stopped.take_if(|s| s.0 == turn).is_none() { self.request(&text, true, early); }
            }
            // Whatever has been shown of it goes away again. Only a stop is obeyed, because that never does harm.
            Own { turn, text } => {
                if let Some(e) = self.early.take_if(|e| e.turn == turn) { self.send(ToHost::Drop { id: e.id }); }
                self.tell(json!({ "on": "heard", "text": "", "settled": 0, "final": true }));
                self.turn = None;
                if self.stopped.take_if(|s| s.0 == turn).is_none() && words::meaning(&text) == Said::Stop { self.stop(); }
            }
            Level { microphone, voice } => self.tell(json!({ "on": "level", "mic": microphone, "voice": voice })),
            Spoken { id, characters } => self.tell(json!({ "on": "spoken", "id": id, "chars": characters, "end": false })),
            Silent { id } => self.tell(json!({ "on": "spoken", "id": id, "chars": null, "end": true })),
            Trouble { place, what, detail } => self.voice_trouble(place, what, &detail),
        }
    }
}

/// Stores the keys in the order in which they were typed. The system's store can take seconds, or ask the user first.
async fn store_keys(store: Store, mut waiting: UnboundedReceiver<(String, String)>, to: UnboundedSender<In>) {
    // What was there before has to be read first, or a new key would be taken for an old one.
    let _ = to.send(In::Keys(keys::all(&store).await));
    while let Some((provider, value)) = waiting.recv().await {
        let kept = keys::set(&store, &provider, &value).await.ok();
        if to.send(In::Stored { provider, kept }).is_err() { return; }
    }
}

fn k_empty(keys: &BTreeMap<String, KeyState>, provider: &str) -> bool { keys[provider].value.is_empty() }

fn way(p: Path) -> &'static str { if p.direct { "direct" } else { "relay" } }

/// After these words of the host there is no point in trying again.
fn is_final(why: &str) -> bool { matches!(why, "taken over" | "busy" | "removed" | "refused") }

/// Keeps one device connected until it is closed. A short break heals by itself.
async fn stay_connected(mut link: watch::Receiver<Option<Link>>, id: String, number: u64, to: UnboundedSender<In>, pictures: Arc<Pictures>, wake: Arc<Notify>) {
    const SHORT: Duration = Duration::from_millis(300);
    let Some(link) = link.wait_for(Option::is_some).await.ok().and_then(|l| l.clone()) else { return };
    let mut pause = SHORT;
    loop {
        if let Ok(session) = link.connect(&id, Duration::from_secs(10)).await {
            let since = Instant::now();
            let why = hold(session, number, &to, &pictures).await;
            let over = is_final(&why);
            if to.send(In::Link(number, News::Down(why))).is_err() || over { return; }
            if since.elapsed() > Duration::from_secs(10) { pause = SHORT; }
        } else if to.send(In::Link(number, News::Down("not there".into()))).is_err() { return; }
        tokio::select! { () = tokio::time::sleep(pause) => pause = (pause * 2).min(Duration::from_secs(15)), () = wake.notified() => pause = SHORT }
    }
}

/// Carries one connection until it ends and tells why it did.
async fn hold(session: Session, number: u64, to: &UnboundedSender<In>, pictures: &Arc<Pictures>) -> String {
    let (line, mut outbox) = unbounded_channel::<ToHost>();
    // When these are not unpacked fast enough, no more are read, and that slows down whoever sends them.
    let (packets, packed) = channel(4);
    let tell = { let to = to.clone(); move |n: News| to.send(In::Link(number, n)).is_ok() };
    tell(News::Up(line.clone(), session.clone()));
    // All of these end with this function.
    let mut parts = JoinSet::new();
    let s = session.clone();
    // What is too long for one message is lost alone. The next one may be a stop.
    parts.spawn(async move { while let Some(m) = outbox.recv().await { let _ = s.send(&m).await; } });
    let (s, t) = (session.clone(), tell.clone());
    parts.spawn(async move {
        let mut newest = 0;
        while let Some(q) = s.receive_quick().await { if let Quick::Pointer { n, x, y } = q && n > newest { newest = n; t(News::Pointer(x, y)); } }
    });
    let s = session.clone();
    parts.spawn(async move { while let Some(p) = s.receive_picture().await { if packets.send(p).await.is_err() { break; } } });
    let (mut path, t) = (session.path(), tell.clone());
    parts.spawn(async move { while path.changed().await.is_ok() { let p = *path.borrow_and_update(); t(News::Path(p)); tokio::time::sleep(Duration::from_secs(1)).await; } });
    let (into, t) = (pictures.writer(), tell.clone());
    std::thread::spawn(move || unpack(packed, into, &line, t));
    while let Some(m) = session.receive::<ToController>().await { if !tell(News::Said(m)) { break; } }
    tokio::time::timeout(Duration::from_secs(1), session.closed()).await.unwrap_or_default()
}

/// Unpacks pictures on a thread of its own. The host hears of each one when it is ready, so it never gets ahead of a slow device.
fn unpack(mut packets: Receiver<dive_link::Packet>, mut into: Writer, line: &UnboundedSender<ToHost>, tell: impl Fn(News) -> bool) {
    let mut decoder = None;
    while let Some(p) = packets.blocking_recv() {
        if decoder.is_none() && p.key { decoder = dive_video::Decoder::new().ok(); }
        match decoder.as_mut().map(|d| d.decode(&p.data, into.next())) {
            Some(Ok(true)) => { let (w, h) = (into.next().w, into.next().h); let n = into.done(); tell(News::Picture(n, w, h, p.n)); }
            Some(Ok(false)) => {}
            Some(Err(_)) | None => { decoder = None; tell(News::Blind); }
        }
        if line.send(ToHost::Got { n: p.n }).is_err() { return; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_gets_old_by_either_clock() {
        let asked = |at: u64| Record { past: Past { at, ..Default::default() }, message: ToHost::Soon, since: Instant::now(), heard: false, aloud: false, ending: false, cut: false, forgotten: false };
        // A phone has slept for half a minute, and `Instant` with it.
        assert!(asked(now() - 30_000).is_late());
        // The clock was set back by an hour.
        assert!(!asked(now()).is_late() && !asked(now() + 3_600_000).is_late());
        assert!(!Record { heard: true, ..asked(now() - 30_000) }.is_late());
    }
}
