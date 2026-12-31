//! The controlled side: who may come in, what the model does, and the person who sits here.
//!
//! One task owns all of this and never waits for anything long. Whatever takes time runs beside it and reports back.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};

use anyhow::Result;
use dive_brain::{Answer, Brain, Event, Failure, Flow, Gate, Memory, Page, Report};
use dive_host::{Closed, Machine, Touch};
use dive_link::{Link, PairError, Session};
use dive_proto::{Blind, By, Card, Mode, NoNote, Part, Phase, Quick, Remember, ToController, ToHost, Trouble, VERSION};
use dive_video::{Live, View};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{sync::{mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel}, oneshot, watch}, task::{AbortHandle, JoinHandle, JoinSet}};

use crate::{hands::Hands, local, store::{Guest, Settings, Store, now}, words};

/// How long a task waits for a controller that went away.
const RETURN: Duration = Duration::from_secs(120);
/// How long a question waits for its answer.
const ANSWER: Duration = Duration::from_secs(300);
/// How long getting the model ready may keep a request waiting.
const WARM: Duration = Duration::from_secs(5);
/// How many messages are kept for a controller that comes back.
const KEPT: usize = 400;
/// An epoch is a time in milliseconds. A number below this one, which would be in 1973, is the age of an opening.
const AGES: u64 = 100_000_000_000;

pub enum In {
    Command(Value),
    /// A window on this computer wants to know everything from now on.
    Client(UnboundedSender<String>),
    Machine(Result<Arc<dyn Machine>, String>),
    Linked(Link),
    /// A paired device has said hello.
    Came { session: Session, name: String, os: String, epoch: u64, seen: u64, look: bool },
    From(u64, ToHost),
    Moved(u64, Quick),
    Gone(u64),
    /// From the model loop with the first number, about the request with the second.
    Brain(u64, u64, Event),
    Done(u64, u64, Result<Option<Report>, Failure>),
    /// What the memory looks like now, and for which device.
    Memory { device: String, page: Page, refused: Option<NoNote>, forgotten: bool },
    Touch(Touch),
    /// Both with the number of the invitation.
    Code(u64, String),
    Paired(u64, Result<Card, PairError>),
    Quit,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
struct Kept { on: bool, awake: bool, remember: bool }

impl Default for Kept { fn default() -> Self { Self { on: false, awake: true, remember: true } } }

/// What this computer remembers. Every device works with the same.
pub fn memory(store: &Store) -> Memory { Memory::open(store.dir(), store.load::<Kept>("host.json").remember) }

/// What the device wants of it.
struct Errand { device: String, what: Remember, n: Option<u64>, text: Option<String>, on: Option<bool> }

impl Errand {
    fn run(self, memory: &Memory) -> In {
        let mut refused = None;
        match self.what {
            Remember::Write => if let Some(t) = self.text.filter(|t| !t.trim().is_empty()) { refused = memory.write_note(self.n, &t, By::User).err().flatten(); },
            Remember::Delete => { if let Some(n) = self.n { memory.delete_note(n); } }
            Remember::Switch => if let Some(on) = self.on { memory.switch(on); },
            Remember::Clear => { memory.clear(); }
            Remember::List | Remember::Unknown => {}
        }
        In::Memory { device: self.device, page: memory.page(), refused, forgotten: self.what == Remember::Clear }
    }
}

/// Works on the memory beside everything else, one thing after the other. The disk can be slow.
fn clerk(memory: Arc<Memory>, to: UnboundedSender<In>) -> UnboundedSender<Errand> {
    let (errands, mut todo) = unbounded_channel::<Errand>();
    tokio::spawn(async move {
        while let Some(e) = todo.recv().await {
            let memory = memory.clone();
            if let Ok(done) = tokio::task::spawn_blocking(move || e.run(&memory)).await { let _ = to.send(done); }
        }
    });
    errands
}

/// The device that controls this one now.
struct Controller {
    number: u64,
    id: String,
    view_only: bool,
    /// Its user only sees this computer among others. Who works here, and whose return is waited for, does not change with that.
    look: bool,
    session: Session,
    out: UnboundedSender<ToController>,
    view: watch::Sender<Option<View>>,
    got: watch::Sender<u32>,
    /// The newest pointer position that was carried out.
    moved: u32,
    /// When it came back and did not know yet that somebody had touched the computer, or that there is a question.
    behind: Option<Instant>,
}

impl Controller {
    /// What comes together with the connection was said before the user could see either of them. It neither lifts the pause nor answers the question.
    fn is_behind(&self) -> bool { self.behind.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) }
}

enum Job { Ask { id: u64, text: String, gate: watch::Receiver<Gate> }, Change(dive_brain::Settings), Warm }

/// The model loop, on its own task. Keeps the key and the conversation of one controller.
struct Mind { number: u64, jobs: UnboundedSender<Job>, flow: watch::Sender<Flow>, words: UnboundedSender<(u64, String)>, settings: dive_brain::Settings }

struct Request { id: u64, text: String, certain: bool }

/// Who was here last, and since when nobody is.
struct Left { id: String, since: Instant, at: u64 }

impl Left {
    /// The first clock stands still while the computer sleeps, the second one can be set back.
    fn is_late(&self) -> bool { self.since.elapsed() > RETURN || now().saturating_sub(self.at) > RETURN.as_millis() as u64 }
}

/// `paused` is what `told` was when the controller heard of the pause, `given` are the requests that it was given on the way. It `listens` to them from
/// its first thought on. What comes earlier is thrown away there, because it can be a rest of the request before.
struct Work { id: u64, text: String, gate: watch::Sender<Gate>, certain: bool, stopped: bool, phase: Phase, pause: Option<Pause>, paused: u64, listens: bool, given: Vec<(u64, String)> }

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pause { Hands, Lost }

/// `told` is what `Book::told` was when the controller heard of it.
struct Question { id: u64, message: ToController, reply: oneshot::Sender<Answer>, since: Instant, told: u64 }

/// A code on this screen. The task waits for somebody to use it and is not there while the network is still starting.
struct Invite { number: u64, task: Option<AbortHandle>, code: String, until: Instant }

impl Drop for Invite { fn drop(&mut self) { if let Some(t) = &self.task { t.abort(); } } }

/// What a device was told, so that a break loses nothing, also when another one was here meanwhile. `log` holds the newest messages, `told` counts all of
/// them, and `shown` is the last state. `opened` is the number that the device has given to its opening of this computer.
#[derive(Default)]
struct Book { log: VecDeque<ToController>, told: u64, epoch: u64, opened: u64, shown: (u64, Option<Phase>) }

struct Host {
    to: UnboundedSender<In>,
    store: Store,
    kept: Kept,
    /// Who may come in could not be written down, for example because the disk is full.
    unsaved: bool,
    clients: Vec<UnboundedSender<String>>,
    guests: Vec<Guest>,
    /// The same list for the task that opens the door.
    allowed: Arc<RwLock<HashSet<String>>>,
    machine: Option<Arc<dyn Machine>>,
    hands: Option<Hands>,
    /// Why this computer cannot be controlled.
    reason: String,
    link: Option<Link>,
    door: Option<AbortHandle>,
    invitation: Option<Invite>,
    controller: Option<Controller>,
    left: Option<Left>,
    mind: Option<Mind>,
    /// How much the model may do on its own. The device that is connected decides.
    mode: watch::Sender<Mode>,
    memory: Arc<Memory>,
    errands: UnboundedSender<Errand>,
    queue: VecDeque<Request>,
    work: Option<Work>,
    /// The parts of the running request, when it is a longer one.
    parts: Vec<Part>,
    question: Option<Question>,
    /// The device that is here or was here last, what it was told, and the same for those before it.
    hearer: String,
    book: Book,
    books: HashMap<String, Book>,
    /// When it has opened this computer, or its last request.
    wanted: Instant,
    /// Requests that have arrived lately. After a break they can come twice.
    heard: VecDeque<u64>,
    /// When the controller's own hands were last written down.
    hands_noted: Option<Instant>,
    numbers: u64,
}

/// Removes, renames or limits a device that can control this one. Also used while the program in the background does not run.
pub fn change_guests(guests: &mut Vec<Guest>, command: &Value) -> bool {
    let id = command["id"].as_str().unwrap_or_default();
    let Some(i) = guests.iter().position(|g| g.id == id) else { return false };
    match command["do"].as_str() {
        Some("forget") => { guests.remove(i); }
        Some("rename") => match command["name"].as_str().map(str::trim) { Some(n) if !n.is_empty() => guests[i].name = n.chars().take(60).collect(), _ => return false },
        Some("guest") => guests[i].view_only = command["view_only"].as_bool().unwrap_or(guests[i].view_only),
        _ => return false,
    }
    true
}

/// Control is switched off while the program in the background does not run. Without this it would be on again after the next start.
pub fn stay_off(dir: &Path) {
    let Ok(store) = Store::open(dir) else { return };
    let _ = store.save("host.json", &Kept { on: false, ..store.load("host.json") });
    local::start_with_the_system(false, dir);
}

/// Runs until this computer is no longer to be controlled and nobody asks for it. Without a `machine` it is the one this program runs on.
pub async fn run(store: Store, machine: Option<Arc<dyn Machine>>, to: UnboundedSender<In>, mut inbox: UnboundedReceiver<In>) {
    let guests: Vec<Guest> = store.load("guests.json");
    let memory = Arc::new(memory(&store));
    let mut host = Host {
        errands: clerk(memory.clone(), to.clone()), memory, parts: Vec::new(), kept: store.load("host.json"), unsaved: false, allowed: Arc::new(RwLock::new(guests.iter().map(|g| g.id.clone()).collect())), guests, store, to, clients: Vec::new(), machine: None, hands: None,
        reason: String::new(), link: None, door: None, invitation: None, controller: None, left: None, mind: None, mode: watch::channel(Mode::default()).0, queue: VecDeque::new(), work: None, question: None, hearer: String::new(), book: Book::default(), books: HashMap::new(), wanted: Instant::now(), heard: VecDeque::new(), hands_noted: None, numbers: 0,
    };
    match machine { Some(m) => host.take(In::Machine(Ok(m))), None => host.find_machine() }
    if host.kept.on { host.open(); }
    let mut second = tokio::time::interval(Duration::from_secs(1));
    let mut idle = 0;
    loop {
        tokio::select! {
            m = inbox.recv() => match m { Some(In::Quit) | None => break, Some(m) => host.take(m) },
            _ = second.tick() => {
                host.tick();
                host.clients.retain(|c| !c.is_closed());
                idle = if host.kept.on || host.unsaved || !host.clients.is_empty() { 0 } else { idle + 1 };
                if idle > 3 { break; }
            }
        }
    }
    let goodbye = host.shut("off");
    if let Some(m) = &host.machine { let _ = m.stay_awake(false); }
    // The program is over right after this, and on a slow line the goodbye takes a moment.
    if let Some(g) = goodbye { let _ = g.await; }
}

impl Host {
    fn take(&mut self, m: In) {
        match m {
            In::Command(c) => self.command(&c),
            In::Client(c) => {
                for v in [self.state(), json!({ "on": "guests", "list": self.guests }), self.code()] { let _ = c.send(v.to_string()); }
                self.clients.push(c);
            }
            In::Machine(Ok(m)) => {
                let (to, last) = (self.to.clone(), Mutex::new(None::<Instant>));
                let _ = m.watch_hands(Box::new(move |t| {
                    // A moving mouse reports up to a thousand times a second.
                    let mut last = last.lock().unwrap();
                    if t == Touch::Hands && last.is_some_and(|l| l.elapsed() < Duration::from_millis(100)) { return; }
                    if t == Touch::Hands { *last = Some(Instant::now()); }
                    let _ = to.send(In::Touch(t));
                }));
                self.hands = Some(Hands::start(m.clone()));
                (self.machine, self.reason) = (Some(m), String::new());
                self.stay_awake();
                self.tell_state();
            }
            In::Machine(Err(why)) => if self.reason != why { self.reason = why; self.tell_state(); },
            In::Linked(link) => if self.kept.on {
                self.link = Some(link);
                if self.invitation.is_some() { self.invite(); }
            },
            In::Came { session, name, os, epoch, seen, look } => self.came(session, name, os, epoch, seen, look),
            In::From(n, m) => if self.controller.as_ref().is_some_and(|c| c.number == n) { self.from(m); },
            In::Moved(n, m) => self.moved(n, m),
            In::Gone(n) => if self.controller.as_ref().is_some_and(|c| c.number == n) { self.gone(); },
            In::Brain(mind, id, e) => if self.mind.as_ref().is_some_and(|m| m.number == mind) { self.brain(id, e); },
            In::Memory { device, page, refused, forgotten } => self.remembers(device, page, refused, forgotten),
            In::Done(mind, id, result) => if self.mind.as_ref().is_some_and(|m| m.number == mind) { self.done(id, result); },
            In::Touch(Touch::Hands) => self.pause(Pause::Hands),
            In::Touch(Touch::EscapeTwice) => self.stop("escape"),
            // The next one who signs in starts this program again, with the new desktop.
            In::Touch(Touch::Gone) => { let _ = self.to.send(In::Quit); }
            In::Code(n, code) => if let Some(i) = self.invitation.as_mut().filter(|i| i.number == n) { i.code = code; let v = self.code(); self.tell(v); },
            // The end of an earlier code says nothing about this one. A device that came with it in the last moment is welcome.
            In::Paired(n, result) => if result.is_ok() || self.invitation.as_ref().is_some_and(|i| i.number == n) { self.paired(result); },
            In::Quit => {}
        }
    }

    fn tick(&mut self) {
        if self.question.as_ref().is_some_and(|q| q.since.elapsed() > ANSWER) { self.settle(Answer::default()); }
        if self.controller.as_ref().is_none_or(|c| c.look) && self.left.as_ref().is_some_and(Left::is_late) { self.forget_controller(); }
        // After the next start a removed device would be back, and control that was switched off would be on again.
        if self.unsaved { self.unsaved = self.store.save("guests.json", &self.guests).is_err() || self.store.save("host.json", &self.kept).is_err(); }
        // Only an error of this program ends the task of the model like that. Its request would never end, and the next one would never begin.
        let Some(Mind { settings: s, .. }) = self.mind.take_if(|m| m.jobs.is_closed()) else { return };
        self.keys(Some(s.key), s.model, s.effort, s.limit_usd);
        let Some((id, certain)) = self.work.as_ref().map(|w| (w.id, w.certain)) else { return };
        self.send(ToController::Say { id, text: String::new(), end: true });
        self.done(id, if certain { Err(Failure::new(Trouble::Other, "the request broke off")) } else { Ok(None) });
    }

    // What this computer tells its own windows.

    fn tell(&mut self, v: Value) {
        let text = v.to_string();
        self.clients.retain(|c| c.send(text.clone()).is_ok());
    }

    fn state(&self) -> Value {
        json!({ "on": "host", "active": self.kept.on, "awake": self.kept.awake, "possible": self.machine.is_some() || self.reason.is_empty(), "reason": self.reason,
            "guest": self.controller.as_ref().map(|c| &c.id), "version": crate::VERSION })
    }

    fn tell_state(&mut self) { let v = self.state(); self.tell(v); }

    fn code(&self) -> Value {
        match &self.invitation {
            Some(i) if !i.code.is_empty() => json!({ "on": "invite", "code": i.code, "link": format!("orion-dive://pair/{}", i.code), "seconds": i.until.saturating_duration_since(Instant::now()).as_secs() }),
            _ => json!({ "on": "invite", "code": null, "link": "", "seconds": 0 }),
        }
    }

    fn command(&mut self, c: &Value) {
        match c["do"].as_str().unwrap_or_default() {
            "host" => {
                if let Some(awake) = c["awake"].as_bool() { self.kept.awake = awake; }
                match c["on"].as_bool() {
                    Some(true) => self.open(),
                    Some(false) => { self.kept.on = false; local::start_with_the_system(false, self.store.dir()); self.shut("off"); }
                    None => {}
                }
                self.stay_awake();
                self.unsaved |= self.store.save("host.json", &self.kept).is_err();
                self.tell_state();
            }
            "invite" => {
                if c["on"].as_bool() == Some(true) {
                    if !self.kept.on { self.command(&json!({ "do": "host", "on": true })); }
                    // The code before it ends now, and nobody shall type it any more.
                    if self.invitation.take().is_some() { let v = self.code(); self.tell(v); }
                    self.invite();
                } else {
                    self.invitation = None;
                    let v = self.code();
                    self.tell(v);
                }
            }
            // Only for now. With the next start of the computer or of the window it is there again.
            "end" => { let _ = self.to.send(In::Quit); }
            "forget" | "rename" | "guest" => {
                let id = c["id"].as_str().unwrap_or_default();
                if !change_guests(&mut self.guests, c) { return; }
                self.guests_changed();
                let watches = self.guests.iter().find(|g| g.id == id).map(|g| g.view_only);
                // Other rights begin with a new connection, which the device makes by itself.
                if self.controller.as_ref().is_some_and(|c| c.id == id && watches != Some(c.view_only)) { self.leave(if watches.is_some() { "again" } else { "removed" }); }
                // What it has begun ends together with its right to work here, also while it is away.
                if watches != Some(false) && self.left.as_ref().is_some_and(|l| l.id == id) { self.forget_controller(); }
                self.tell_state();
            }
            _ => {}
        }
    }

    fn guests_changed(&mut self) {
        *self.allowed.write().unwrap() = self.guests.iter().map(|g| g.id.clone()).collect();
        self.books.retain(|d, _| self.guests.iter().any(|g| g.id == *d));
        self.unsaved |= self.store.save("guests.json", &self.guests).is_err();
        let v = json!({ "on": "guests", "list": self.guests });
        self.tell(v);
    }

    // The door.

    /// Tries until there is a screen. After a cold start this program can be faster than the desktop.
    fn find_machine(&self) {
        let to = self.to.clone();
        std::thread::spawn(move || loop {
            match dive_host::this_machine() {
                Ok(m) => { let _ = to.send(In::Machine(Ok(Arc::from(m)))); return; }
                Err(e) => if to.send(In::Machine(Err(e.downcast_ref::<dive_host::Impossible>().map_or("no_screen", |i| i.name()).into()))).is_err() { return; }
            }
            std::thread::sleep(Duration::from_secs(10));
        });
    }

    fn open(&mut self) {
        self.kept.on = true;
        local::start_with_the_system(true, self.store.dir());
        if self.door.is_some() { return; }
        let (to, key, allowed) = (self.to.clone(), self.store.path("host.key"), self.allowed.clone());
        self.door = Some(tokio::spawn(async move {
            let link = crate::network(key).await;
            let _ = to.send(In::Linked(link.clone()));
            let may = move |id: &str| allowed.read().unwrap().contains(id);
            while let Some(session) = link.accept(&may).await { tokio::spawn(greet(session, to.clone())); }
        }).abort_handle());
    }

    /// Ends every connection. The settings stay. What is returned ends when the other devices know.
    fn shut(&mut self, why: &str) -> Option<JoinHandle<()>> {
        self.leave(why);
        self.forget_controller();
        self.invitation = None;
        if let Some(task) = self.door.take() { task.abort(); }
        self.link.take().map(|link| tokio::spawn(async move { link.close().await }))
    }

    fn invite(&mut self) {
        // Who may only watch would read the code in the picture and come back with full rights.
        if self.controller.as_ref().is_some_and(|c| c.view_only) { self.leave("later"); self.tell_state(); }
        self.numbers += 1;
        let number = self.numbers;
        self.invitation = Some(Invite { number, task: None, code: String::new(), until: Instant::now() + dive_link::CODE_LIFE });
        let Some(link) = self.link.clone() else { return };
        let (to, me) = (self.to.clone(), Card { id: link.id(), ..self.me() });
        let task = tokio::spawn(async move {
            let result = match link.invite(me).await {
                Ok(mut i) => { let _ = to.send(In::Code(number, i.code().into())); i.done().await }
                Err(_) => Err(PairError::NotFound),
            };
            let _ = to.send(In::Paired(number, result));
        });
        if let Some(i) = &mut self.invitation { i.task = Some(task.abort_handle()); }
    }

    fn paired(&mut self, result: Result<Card, PairError>) {
        self.invitation = None;
        let v = self.code();
        self.tell(v);
        let card = match result {
            Ok(c) => c,
            Err(PairError::Expired) => return,
            Err(_) => return self.tell(json!({ "on": "trouble", "where": "pair", "what": "network", "detail": "" })),
        };
        // Pairing again does not give a device more rights.
        let view_only = self.guests.iter().any(|g| g.id == card.id && g.view_only);
        let guest = Guest { id: card.id, name: card.name, os: card.os, view_only, seen: now() };
        self.store.note(&guest.id, "paired", json!({ "name": guest.name }));
        self.guests.retain(|g| g.id != guest.id);
        self.guests.push(guest.clone());
        self.guests_changed();
        if !view_only { self.notify(words::added(&guest.name)); }
        self.tell(json!({ "on": "paired", "side": "guest", "device": guest }));
    }

    fn me(&self) -> Card {
        let name = self.store.load::<Settings>("settings.json").name;
        Card { id: String::new(), name: if name.is_empty() { dive_host::system::computer_name() } else { name }, os: std::env::consts::OS.into() }
    }

    fn notify(&self, text: String) { self.quietly(move |m| { let _ = m.notify("Orion Dive", &text); }); }

    /// Does something on the machine after the hands have done what they were told before.
    fn quietly(&self, f: impl FnOnce(&dyn Machine) + Send + 'static) { if let Some(h) = &self.hands { h.then(Box::new(f)); } }

    fn stay_awake(&self) { let on = self.kept.on && self.kept.awake; self.quietly(move |m| { let _ = m.stay_awake(on); }); }

    // The device that controls this computer.

    fn came(&mut self, session: Session, name: String, os: String, epoch: u64, seen: u64, look: bool) {
        // When this computer has slept, nobody has looked at the clock since.
        self.tick();
        let id = session.peer().to_string();
        let Some(machine) = self.machine.clone() else { return session.close("no screen") };
        let Some(guest) = self.guests.iter_mut().find(|g| g.id == id) else { return session.close("removed") };
        // A page with the computers comes and goes with every look at the phone. That it is there is told, but not every minute.
        let again = look && now().saturating_sub(guest.seen) < 600_000;
        (guest.seen, guest.os) = (now(), os);
        if guest.name.is_empty() { guest.name = name; }
        let guest = guest.clone();
        // Somebody who may only watch does not push out the one who works, nor the one whose work waits for him. Somebody who only looks pushes out nobody.
        let other = self.controller.as_ref().filter(|c| c.id != id);
        let works = other.is_some_and(|c| !c.view_only && !c.look) || self.work.is_some() && self.left.as_ref().is_some_and(|l| l.id != id);
        if (guest.view_only || look) && works || look && other.is_some() { return session.close("busy"); }
        // The one that the user turned to last stays. Another one may get through long after it was opened, or find its way back by itself.
        let age = (epoch < AGES).then(|| Duration::from_millis(epoch));
        if works && age.is_none_or(|a| a > self.wanted.elapsed()) { return session.close("taken over"); }
        if guest.view_only && self.invitation.is_some() { return session.close("later"); }
        self.leave(if self.controller.as_ref().is_some_and(|c| c.id == id) { "again" } else { "taken over" });
        if !again && self.left.as_ref().is_none_or(|l| l.id != id) { self.notify(words::connected(&guest.name)); }
        if !look { self.settle_in(&id); }
        self.numbers += 1;
        let number = self.numbers;
        let (out, messages) = unbounded_channel();
        let (view, view_seen) = watch::channel(None);
        let (got, got_seen) = watch::channel(0);
        let size = machine.size();
        tokio::spawn(speak(session.clone(), messages));
        tokio::spawn(listen(session.clone(), number, self.to.clone()));
        tokio::spawn(show(session.clone(), machine, view_seen, got_seen, out.clone()));
        if self.hearer != id {
            let book = self.books.remove(&id).unwrap_or_default();
            self.books.insert(std::mem::replace(&mut self.hearer, id.clone()), std::mem::replace(&mut self.book, book));
        }
        let b = &mut self.book;
        let first = b.told - b.log.len() as u64;
        let goes_on = age.is_none() && epoch == b.epoch && (first..=b.told).contains(&seen);
        let unknown = |told: u64| !goes_on || seen < told;
        let behind = self.work.as_ref().is_some_and(|w| w.pause == Some(Pause::Hands) && unknown(w.paused)) || self.question.as_ref().is_some_and(|q| unknown(q.told));
        if !goes_on {
            // Whoever comes back and does not know this epoch has heard nothing of it, not even the welcome. Whoever opens this computer anew does not want to hear the past.
            if age.is_some() && (seen == 0 || seen != b.opened) { b.log.clear(); }
            if let Some(a) = age {
                b.opened = seen;
                if !look { self.wanted = Instant::now().checked_sub(a).unwrap_or(self.wanted); }
            }
            (b.epoch, b.told) = (now(), b.log.len() as u64);
        }
        let me = self.me();
        let _ = out.send(ToController::Welcome { v: VERSION, name: me.name, os: me.os, w: size.0, h: size.1, view_only: guest.view_only, epoch: self.book.epoch });
        for m in self.book.log.iter().skip(if goes_on { (seen - first) as usize } else { 0 }) { let _ = out.send(m.clone()); }
        self.store.note(&id, "connected", json!({ "name": guest.name }));
        self.controller = Some(Controller { number, id, view_only: guest.view_only, look, session, out, view, got, moved: 0, behind: behind.then(Instant::now) });
        if !goes_on {
            self.book.shown = (0, None);
            self.show_phase();
            if let Some(w) = &mut self.work { w.paused = self.book.told; }
            // Nobody has to wait for the next change of the list.
            if let Some(id) = self.work.as_ref().map(|w| w.id).filter(|_| !self.parts.is_empty()) { let parts = self.parts.clone(); self.send(ToController::Job { id, parts }); }
            if let Some(m) = self.question.as_ref().map(|q| q.message.clone()).filter(|m| !self.book.log.contains(m)) { self.send(m); }
            if let Some(q) = &mut self.question { q.told = self.book.told; }
        }
        self.guests_changed();
        self.tell_state();
    }

    /// This computer belongs to this device now. What the one before it has left behind is forgotten.
    fn settle_in(&mut self, id: &str) {
        if self.left.as_ref().is_some_and(|l| l.id == id) { self.drop_guess(); } else { self.forget_controller(); }
        self.left = None;
    }

    /// The connection broke.
    fn gone(&mut self) {
        self.leave("lost");
        self.drop_guess();
        self.pause(Pause::Lost);
        self.tell_state();
    }

    /// Withdraws a sentence that was not certain yet. Nobody can finish it on another line than the one it came from.
    fn drop_guess(&mut self) {
        self.queue.retain(|r| r.certain);
        if let Some(w) = self.work.as_mut().filter(|w| !w.certain) { w.stopped = true; w.gate.send_replace(Gate::Drop); }
    }

    fn leave(&mut self, why: &str) {
        let Some(c) = self.controller.take() else { return };
        c.session.close(why);
        if let Some(h) = &self.hands { h.release(); }
        // Full access lasts as long as the connection.
        self.mode.send_if_modified(|m| if *m == Mode::Full { *m = Mode::default(); true } else { false });
        self.store.note(&c.id, "disconnected", json!({ "why": why }));
        if !c.look { self.left = Some(Left { id: c.id, since: Instant::now(), at: now() }); }
    }

    /// Ends the work of a device that will not come back, and forgets its key.
    fn forget_controller(&mut self) {
        if let Some(h) = &self.hands { h.forget(); }
        let works = self.work.as_ref().is_some_and(|w| w.certain);
        self.forget_mind();
        // It hears of this if it comes back after all.
        if works { self.show_phase(); }
        self.mode.send_replace(Mode::default());
        self.left = None;
    }

    fn forget_mind(&mut self) {
        self.stop("gone");
        self.mind = None;
        let Some(w) = self.work.take().filter(|w| w.certain) else { return };
        self.quietly(|m| { let _ = m.show_frame(false); });
        // The model does not come to the end of what it was saying.
        self.send(ToController::Say { id: w.id, text: String::new(), end: true });
        self.show_parts(w.id, Vec::new());
    }

    fn send(&mut self, m: ToController) {
        if m.lasts() {
            self.book.told += 1;
            self.book.log.push_back(m.clone());
            if self.book.log.len() > KEPT { self.book.log.pop_front(); }
        }
        if let Some(c) = &self.controller { let _ = c.out.send(m); }
    }

    fn who(&self) -> String { self.controller.as_ref().map(|c| c.id.clone()).or(self.left.as_ref().map(|l| l.id.clone())).unwrap_or_default() }

    /// Also in here nothing stands that is a secret.
    fn note(&self, what: &str, more: Value) { self.store.note(&self.who(), what, self.memory.veiled(&more)); }

    fn from(&mut self, m: ToHost) {
        // Whoever only looks has nothing to say. With the first word that changes something, the user has turned to this computer.
        let quiet = matches!(m, ToHost::View { .. } | ToHost::Got { .. } | ToHost::Stop | ToHost::Drop { .. } | ToHost::Hello { .. } | ToHost::Memory { what: Remember::List, .. } | ToHost::Unknown);
        if let Some(c) = self.controller.as_mut().filter(|c| c.look && !c.view_only && !quiet) {
            c.look = false;
            let id = c.id.clone();
            self.wanted = Instant::now();
            self.settle_in(&id);
        }
        let Some(c) = &self.controller else { return };
        match m {
            ToHost::View { on, max_w, max_h, fps } => { c.view.send_replace(on.then_some(View { w: max_w.clamp(160, 3840), h: max_h.clamp(120, 2160), fps: fps.clamp(1, 60) })); }
            ToHost::Got { n } => { c.got.send_replace(n); }
            _ if c.view_only => {}
            ToHost::Keys { claude, model, effort, limit_usd } => {
                self.keys(claude, model, effort, limit_usd);
                if self.work.as_ref().is_some_and(|w| w.pause == Some(Pause::Lost)) { self.go_on(); }
            }
            ToHost::Soon => if let Some(m) = &self.mind { let _ = m.jobs.send(Job::Warm); },
            ToHost::Ask { id, text, early } => {
                // A sentence that is still being spoken replaces the earlier versions of itself.
                if early { self.queue.retain(|r| r.certain); }
                if self.heard.contains(&id) {
                    // What came after the first time is in the log, unless that has begun anew. Then its end was told to nobody who still knows it.
                    let told = self.book.log.contains(&ToController::Heard { id });
                    self.send(ToController::Heard { id });
                    if !told { self.book.shown = (0, None); self.show_phase(); }
                    return;
                }
                self.queue.retain(|r| r.id != id);
                if self.work.as_ref().is_none_or(|w| w.id != id || w.stopped) { self.queue.push_back(Request { id, text, certain: false }); }
                if early { self.next(); } else { self.certain(id); }
            }
            ToHost::Go { id } => self.certain(id),
            ToHost::Drop { id } => {
                self.queue.retain(|r| r.id != id);
                match &mut self.work {
                    Some(w) if w.id == id => if w.certain { self.end("controller") } else { self.drop_guess() },
                    // Only more words can take it back from a task that was given it.
                    Some(w) => if let Some(i) = w.given.iter().position(|g| g.0 == id) && let Some(m) = &self.mind { let _ = m.words.send((id, format!("This no longer counts, leave it: {}", w.given.remove(i).1))); },
                    None => {}
                }
            }
            ToHost::Answer { id, yes, session } => if self.question.as_ref().is_some_and(|q| q.id == id) { self.settle(Answer { yes, session: yes && session, words: false }); },
            ToHost::Mode { mode } => if self.mode.send_if_modified(|m| std::mem::replace(m, mode) != mode) {
                self.note("mode", json!({ "mode": mode }));
                if mode == Mode::Look { self.settle(Answer::default()); }
            },
            ToHost::Memory { what, n, text, on } => {
                if let (Remember::Switch, Some(on)) = (what, on) { self.kept.remember = on; let _ = self.store.save("host.json", &self.kept); }
                if !matches!(what, Remember::List | Remember::Unknown) { self.note("memory", json!({ "do": what, "n": n, "on": on })); }
                let _ = self.errands.send(Errand { device: self.who(), what, n, text, on });
            }
            ToHost::Stop => self.stop("controller"),
            ToHost::Resume => if !c.is_behind() { self.go_on(); },
            ToHost::Input(input) => {
                self.own_hands();
                if let Some(h) = &self.hands { h.input(input); }
            }
            ToHost::Hello { .. } | ToHost::Unknown => {}
        }
    }

    fn moved(&mut self, number: u64, m: Quick) {
        let (Some(c), Quick::Move { n, x, y }) = (&mut self.controller, m) else { return };
        if c.number != number || c.view_only || c.look || n <= c.moved { return; }
        c.moved = n;
        self.own_hands();
        if let Some(h) = &self.hands { h.move_to(x, y); }
    }

    fn own_hands(&mut self) {
        self.pause(Pause::Hands);
        if self.hands_noted.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) { self.hands_noted = Some(Instant::now()); self.note("hands", json!({})); }
    }

    // The model.

    fn keys(&mut self, claude: Option<String>, model: String, effort: String, limit_usd: f64) {
        let Some(key) = claude.filter(|k| !k.is_empty()) else {
            let running = self.work.as_ref().filter(|w| w.certain).map(|w| w.id);
            self.forget_mind();
            if let Some(id) = running { self.done(id, Err(Failure::new(Trouble::NoKey, ""))); }
            return;
        };
        let settings = dive_brain::Settings { key, model, effort, limit_usd, base_url: std::env::var("ANTHROPIC_BASE_URL").ok() };
        if let Some(m) = &mut self.mind { m.settings = settings.clone(); let _ = m.jobs.send(Job::Change(settings)); return; }
        let Some(machine) = self.machine.clone() else { return };
        let (out, events) = unbounded_channel();
        let (flow, flow_seen) = watch::channel(Flow::Run);
        let (words, heard) = unbounded_channel();
        let (jobs, todo) = unbounded_channel();
        match Brain::new(machine, settings.clone(), self.mode.subscribe(), out, flow_seen, heard) {
            Ok(brain) => {
                self.numbers += 1;
                let from = self.guests.iter().find(|g| g.id == self.who()).map(|g| g.name.clone()).unwrap_or_default();
                let brain = brain.remembering(self.memory.clone(), &from);
                tokio::spawn(think(self.numbers, brain, events, todo, flow.subscribe(), self.to.clone()));
                self.mind = Some(Mind { number: self.numbers, jobs, flow, words, settings });
            }
            Err(e) => self.send(ToController::Trouble { id: 0, what: Trouble::Other, detail: format!("{e:#}") }),
        }
    }

    /// The request is no longer a guess. While another one runs, it is given to that one.
    fn certain(&mut self, id: u64) {
        let begun = self.work.as_ref().is_some_and(|w| w.id == id && !w.certain && !w.stopped);
        if !begun && !self.queue.iter().any(|r| r.id == id) { return; }
        self.wanted = Instant::now();
        self.heard.push_back(id);
        if self.heard.len() > 50 { self.heard.pop_front(); }
        self.send(ToController::Heard { id });
        let behind = self.controller.as_ref().is_some_and(Controller::is_behind);
        // Whoever says something else means no.
        if !behind { self.settle(Answer { words: true, ..Default::default() }); }
        if let Some(w) = self.work.as_mut().filter(|_| begun) {
            w.certain = true;
            w.gate.send_replace(Gate::Go);
            self.begun();
            return self.give();
        }
        let Some(r) = self.queue.iter_mut().find(|r| r.id == id) else { return };
        r.certain = true;
        let text = r.text.clone();
        if self.work.as_ref().is_some_and(|w| w.certain && !w.stopped) {
            self.note("ask", json!({ "id": id, "text": text }));
            self.give();
            if !behind { self.go_on(); }
        }
        self.next();
    }

    /// Everything that waits goes to the running task, in the order in which it was said. A newer word never gets there before an older one.
    fn give(&mut self) {
        let (Some(w), Some(m)) = (self.work.as_mut().filter(|w| w.certain && !w.stopped && w.listens), &self.mind) else { return };
        for r in self.queue.iter().filter(|r| r.certain) {
            if w.given.iter().any(|g| g.0 == r.id) { continue; }
            w.given.push((r.id, r.text.clone()));
            let _ = m.words.send((r.id, r.text.clone()));
        }
    }

    fn next(&mut self) {
        if self.work.is_some() { return; }
        let certain = self.queue.iter().position(|r| r.certain);
        let Some(mind) = &self.mind else {
            // A guess stays until it is certain. Told before the user has finished, the trouble would be lost, and nothing would answer the sentence.
            let Some(r) = certain.and_then(|i| self.queue.remove(i)) else { return };
            self.send(ToController::Trouble { id: r.id, what: Trouble::NoKey, detail: String::new() });
            return self.next();
        };
        let Some(r) = self.queue.remove(certain.unwrap_or(0)) else { return };
        let (gate, seen) = watch::channel(if r.certain { Gate::Go } else { Gate::Wait });
        mind.flow.send_replace(Flow::Run);
        let _ = mind.jobs.send(Job::Ask { id: r.id, text: r.text.clone(), gate: seen });
        self.work = Some(Work { id: r.id, text: r.text, gate, certain: r.certain, stopped: false, phase: Phase::Looking, pause: None, paused: 0, listens: false, given: Vec::new() });
        if r.certain { self.begun(); }
        // The one before it has ended in a break.
        if self.controller.is_none() { self.pause(Pause::Lost); }
    }

    /// From here on the request may act.
    fn begun(&mut self) {
        if let Some(w) = &self.work { self.note("ask", json!({ "id": w.id, "text": w.text })); }
        self.quietly(|m| { let _ = m.show_frame(true); });
        self.show_phase();
    }

    fn brain(&mut self, id: u64, e: Event) {
        match e {
            // The end is told together with everything that belongs to it.
            Event::Phase(Phase::Done | Phase::Failed | Phase::Paused) => {}
            Event::Phase(p) => {
                if let Some(w) = &mut self.work { w.phase = p; w.listens |= p == Phase::Thinking; }
                self.show_phase();
                self.give();
            }
            Event::Say(text, end) => self.send(ToController::Say { id, text, end }),
            Event::Mark(m) => self.send(ToController::Mark(m)),
            Event::Did { deed, name, detail, ok, refused } => {
                self.note("did", json!({ "id": id, "deed": deed, "name": name, "ok": ok, "refused": refused, "detail": detail }));
                self.send(ToController::Did { id, deed, name, detail, ok, refused });
            }
            Event::Job(parts) => self.show_parts(id, parts),
            Event::Memory { forgotten } => {
                if forgotten { self.note("memory", json!({ "id": id, "do": Remember::Clear })); }
                if forgotten { self.forgotten(); }
                let _ = self.errands.send(Errand { device: self.who(), what: Remember::List, n: None, text: None, on: None });
            }
            Event::Figure(f) => self.send(ToController::Value { label: f.label.into(), number: f.number, unit: f.unit.into(), part: f.part }),
            Event::Cost { task, total } => { let limit_usd = self.mind.as_ref().map_or(0.0, |m| m.settings.limit_usd); self.send(ToController::Cost { usd_task: task, usd_total: total, limit_usd }); }
            Event::Steers(sentence) => self.note("steers", json!({ "id": id, "sentence": sentence })),
            // From here on it belongs to this request, also when that one fails later.
            Event::Taken(n) => { self.queue.retain(|r| r.id != n); self.send(ToController::Taken { id: n, into: id }); }
            Event::Checked { step, judgement, .. } => self.note("checked", json!({ "id": id, "step": step, "judged": judgement })),
            Event::Confirm { question, reply } => {
                // An answer can be on its way for so long that this program has started anew meanwhile. The time does not begin again.
                let id = now();
                self.note("question", json!({ "id": id, "question": question }));
                let message = ToController::Confirm { id, question: *question };
                self.send(message.clone());
                self.question = Some(Question { id, message, reply, since: Instant::now(), told: self.book.told });
            }
        }
    }

    fn done(&mut self, id: u64, result: Result<Option<Report>, Failure>) {
        self.settle(Answer::default());
        self.work = None;
        self.show_parts(id, Vec::new());
        let phase = match result {
            Ok(None) => None,
            Ok(Some(report)) => {
                self.note("done", json!({ "id": id, "answer": report.answer, "usd": report.usd, "seconds": report.total.as_secs_f32(), "conversations": report.conversations }));
                Some(Phase::Done)
            }
            Err(f) => {
                self.note("failed", json!({ "id": id, "why": f.what, "detail": f.to_string() }));
                self.send(ToController::Trouble { id, what: f.what, detail: f.to_string() });
                // The others would fail in the same way. A guess has to become certain first, so that the trouble comes after the words.
                if matches!(f.what, Trouble::NoKey | Trouble::KeyRefused | Trouble::NoCredit | Trouble::Limit) { self.queue.retain(|r| !r.certain); }
                Some(Phase::Failed)
            }
        };
        if let Some(phase) = phase {
            self.quietly(|m| { let _ = m.show_frame(false); });
            self.send(ToController::State { id, phase });
            self.book.shown = (id, Some(phase));
        }
        self.next();
    }

    /// The device deletes its own list as well. When it is away just now, it hears of this as soon as it is back.
    fn forgotten(&mut self) { self.send(ToController::Forgotten); }

    /// Tells the device what the memory looks like. Another one that has come meanwhile has not asked for anything.
    fn remembers(&mut self, device: String, page: Page, refused: Option<NoNote>, forgotten: bool) {
        if self.who() != device { return; }
        if forgotten { self.forgotten(); }
        if self.controller.as_ref().is_some_and(|c| !c.view_only) { self.send(ToController::Memory { on: page.on, notes: page.notes, requests: page.requests, since: page.since, refused }); }
    }

    fn show_parts(&mut self, id: u64, parts: Vec<Part>) {
        if self.parts == parts { return; }
        self.parts = parts.clone();
        self.send(ToController::Job { id, parts });
    }

    /// Tells the controller what is going on, when that has changed.
    fn show_phase(&mut self) {
        let now = match &self.work {
            Some(w) if w.certain => (w.id, if w.pause.is_some() { Phase::Paused } else { w.phase }),
            Some(_) => return,
            None => (0, Phase::Idle),
        };
        if self.book.shown == (now.0, Some(now.1)) { return; }
        self.book.shown = (now.0, Some(now.1));
        self.send(ToController::State { id: now.0, phase: now.1 });
    }

    fn pause(&mut self, why: Pause) {
        let Some(w) = self.work.as_mut().filter(|w| w.certain && !w.stopped) else { return };
        // Hands stay the reason when the connection breaks as well.
        if w.pause == Some(why) || w.pause == Some(Pause::Hands) { return; }
        w.pause = Some(why);
        if let Some(m) = &self.mind { m.flow.send_if_modified(|f| std::mem::replace(f, Flow::Pause) == Flow::Run); }
        if why == Pause::Hands { self.note("paused", json!({})); }
        self.show_phase();
        if let Some(w) = &mut self.work { w.paused = self.book.told; }
    }

    fn go_on(&mut self) {
        let Some(w) = self.work.as_mut().filter(|w| w.pause.is_some() && !w.stopped) else { return };
        w.pause = None;
        if let Some(m) = &self.mind { m.flow.send_replace(Flow::Run); }
        self.show_phase();
    }

    fn stop(&mut self, by: &str) {
        // What has waited ends together with the running request. The controller cannot know that when somebody here stops it.
        let into = self.work.as_ref().map_or(0, |w| w.id);
        for r in std::mem::take(&mut self.queue) { if r.certain { self.send(ToController::Taken { id: r.id, into }); } }
        self.end(by);
    }

    /// Ends what runs now. What waits behind it comes next.
    fn end(&mut self, by: &str) {
        self.settle(Answer::default());
        let Some(w) = self.work.as_mut().filter(|w| !w.stopped) else { return };
        (w.stopped, w.pause) = (true, None);
        if !w.certain { w.gate.send_replace(Gate::Drop); }
        if let Some(m) = &self.mind { m.flow.send_replace(Flow::Stop); }
        self.note("stop", json!({ "by": by }));
    }

    fn settle(&mut self, answer: Answer) {
        let Some(q) = self.question.take() else { return };
        let _ = q.reply.send(answer);
        self.note("answer", json!({ "id": q.id, "yes": answer.yes, "session": answer.session }));
        self.send(ToController::Settled { id: q.id, yes: answer.yes });
    }
}

/// A new connection has a few seconds to say who it is.
async fn greet(session: Session, to: UnboundedSender<In>) {
    match tokio::time::timeout(Duration::from_secs(5), session.receive::<ToHost>()).await {
        Ok(Some(ToHost::Hello { name, os, epoch, seen, look, .. })) => { let _ = to.send(In::Came { session, name: name.chars().take(60).collect(), os, epoch, seen, look }); }
        _ => session.close("no hello"),
    }
}

async fn speak(session: Session, mut messages: UnboundedReceiver<ToController>) {
    while let Some(m) = messages.recv().await { if session.send(&m).await.is_err() { break; } }
}

async fn listen(session: Session, number: u64, to: UnboundedSender<In>) {
    let (quick, fast) = (session.clone(), to.clone());
    let moves = tokio::spawn(async move { while let Some(m) = quick.receive_quick().await { if fast.send(In::Moved(number, m)).is_err() { break; } } });
    while let Some(m) = session.receive::<ToHost>().await { if to.send(In::From(number, m)).is_err() { break; } }
    moves.abort();
    let _ = to.send(In::Gone(number));
}

/// Sends the live picture, the pointer, and why there is no picture, until the connection ends.
async fn show(session: Session, machine: Arc<dyn Machine>, view: watch::Receiver<Option<View>>, got: watch::Receiver<u32>, out: UnboundedSender<ToController>) {
    let work = async {
        let (mut last, mut moves) = (0, 0);
        loop {
            let (put, dive_video::Sight { mut pictures, mut pointer, mut blind }) = dive_video::channel(1, last);
            let mut eyes = JoinSet::new();
            eyes.spawn(dive_video::watch_screen(machine.clone(), view.clone(), got.clone(), put));
            // On a slow line a picture takes its time. The pointer does not wait for it.
            let pictures = async {
                while let Some(Live { n, encoded: e }) = pictures.recv().await {
                    last = n;
                    if session.send_picture(dive_link::Packet { n, key: e.key, w: e.w, h: e.h, data: e.data }).await.is_err() { return true; }
                }
                false
            };
            let rest = async {
                loop {
                    tokio::select! {
                        Ok(()) = pointer.changed() => { let (x, y) = *pointer.borrow_and_update(); moves += 1; session.send_quick(Quick::Pointer { n: moves, x, y }); }
                        Ok(()) = blind.changed() => if let Some((n, why)) = *blind.borrow_and_update() { let _ = out.send(ToController::Blind { n, why: reason(why) }); },
                        else => std::future::pending().await,
                    }
                }
            };
            if tokio::select! { over = pictures => over, () = rest => true } { return; }
            // The loop itself has broken off.
            let _ = out.send(ToController::Blind { n: last, why: Blind::Other });
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    };
    tokio::select! { () = work => {} _ = session.closed() => {} }
}

fn reason(why: dive_video::Blind) -> Blind {
    match why { dive_video::Blind::Closed(Closed::Locked) => Blind::Locked, dive_video::Blind::Closed(Closed::Asks) => Blind::Asks, dive_video::Blind::Broken => Blind::Other }
}

/// Carries out one job after the other. The events of a job always come before its result.
async fn think(number: u64, mut brain: Brain, mut events: UnboundedReceiver<Event>, mut jobs: UnboundedReceiver<Job>, mut flow: watch::Receiver<Flow>, to: UnboundedSender<In>) {
    while let Some(job) = jobs.recv().await {
        let (id, text, gate) = match job {
            // Whatever is wrong will come up with the next request, where it can be shown.
            Job::Change(s) => { let _ = brain.change(s); continue; }
            Job::Warm => {
                // Of no use for a request that is here already. And when the service does not answer, the next one may be stopped while it waits for this.
                if jobs.is_empty() {
                    flow.mark_unchanged();
                    let stopped = async { while flow.changed().await.is_ok() && *flow.borrow_and_update() != Flow::Stop {} };
                    tokio::select! { _ = brain.warm_up() => {} () = tokio::time::sleep(WARM) => {} () = stopped => {} }
                }
                while let Ok(e) = events.try_recv() { let _ = to.send(In::Brain(number, 0, e)); }
                continue;
            }
            Job::Ask { id, text, gate } => (id, text, gate),
        };
        let result = {
            let mut asking = std::pin::pin!(brain.ask_early(&text, gate));
            loop {
                tokio::select! {
                    biased;
                    Some(e) = events.recv() => { let _ = to.send(In::Brain(number, id, e)); }
                    r = &mut asking => break r,
                }
            }
        };
        while let Ok(e) = events.try_recv() { let _ = to.send(In::Brain(number, id, e)); }
        if to.send(In::Done(number, id, result)).is_err() { return; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_has_left_is_late_by_either_clock() {
        let left = |at: u64| Left { id: String::new(), since: Instant::now(), at };
        // The computer has slept for three minutes, and `Instant` with it.
        assert!(left(now() - 180_000).is_late());
        // The clock was set back by an hour.
        assert!(!left(now()).is_late() && !left(now() + 3_600_000).is_late());
    }
}
