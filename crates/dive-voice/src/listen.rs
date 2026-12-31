//! From the sound of the microphone to sentences. The connection to the provider is open only while somebody may be speaking,
//! and no word is lost when it breaks.

use std::{collections::VecDeque, time::Duration};

use tokio::{sync::mpsc::{UnboundedReceiver, UnboundedSender, WeakUnboundedSender}, time::{Instant, sleep}};

use crate::{Event, Settings, Trouble, ear::RATE, net::{Fault, Incoming, Wire}, provider::{self, Ending, Heard, Listener}, resample::Resampler, speak, stage::{self, Stage}, text::{echo, plain}};

/// Kept from before the first sound of a sentence: half a second, and what it takes to notice that somebody speaks.
const BEFORE: usize = RATE * 7 / 10;
/// Kept of a finished sentence, because the next one may have begun already.
const AFTER: usize = RATE * 3 / 10;
const LONGEST: usize = RATE * 75;
/// Speech that the provider does not react to in this time was a noise.
const NOTHING: Duration = Duration::from_secs(3);
/// An open connection costs money. After so much silence it is closed, and the next word opens it again.
const IDLE: Duration = Duration::from_secs(20);
/// What was said longer ago than this is not carried out any more when the connection comes back.
const STALE: Duration = Duration::from_secs(10);
/// After so much silence a sentence that is probably over is over. The detector has waited for half a second before it.
const SURE: Duration = Duration::from_millis(650);
/// Some languages make the provider careful, and it says nothing until it is certain. After this silence a text that reads like
/// a whole sentence is probably one, which can still be taken back, and after the second one it certainly is.
const GUESS: Duration = Duration::from_millis(350);
const AGREED: Duration = Duration::from_millis(450);
/// The provider has ended a sentence while somebody was still speaking. If nothing follows, that was a noise.
const HOLD: Duration = Duration::from_millis(1500);
/// A provider that does not end a sentence is told to, and then waited for no longer than this.
const REMIND: Duration = Duration::from_secs(8);
const PATIENCE: Duration = Duration::from_secs(4);
/// The longest time a provider may ask us to stay away.
const AWAY: Duration = Duration::from_secs(60);
/// Silence that ends a sentence when the provider leaves that to us.
const PAUSE: Duration = Duration::from_millis(350);
/// Power of a voice that is certainly not far away, 40 dB below the loudest that a sample can be.
const CLEAR: f32 = 1e5;
/// Somebody seemed to speak, and after so much silence there is still no word: a noise. The voice goes on, and is silent again when
/// a word comes after all.
const REST: Duration = Duration::from_millis(1000);
/// The same for a sound that does not end.
const NOISE: Duration = Duration::from_millis(2500);
/// Fingers are quicker than tongues. The longest time that still counts after the button was released.
const LATE: Duration = Duration::from_millis(250);

pub enum Order {
    Listen(bool),
    Talk(bool),
    Change(Settings),
    /// From the sound thread: the microphone is there, somebody speaks, what was heard at 16 kHz.
    Microphone(bool),
    Speech(bool),
    Sound(Vec<i16>),
    /// What was heard of an answer until now, and how it would have gone on.
    Said(String, String),
}

/// Speech that is noticed later than this after the end of the computer's own voice comes from somebody else. People answer quickly.
const ROOM: Duration = Duration::from_millis(150);

/// How certain the end of the sentence is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Open,
    /// Decided here. The sound until this moment still belongs to the sentence.
    Until(Instant),
    /// The provider was told, its last word is awaited.
    Asked(Instant),
}

struct Line {
    wire: Wire,
    codec: Box<dyn Listener>,
    ending: Ending,
    born: Instant,
    open: bool,
    /// When something was sent last.
    sent: Instant,
    rate: Option<Resampler>,
    /// The settings have changed since.
    old: bool,
}

pub struct Listening {
    settings: Settings,
    out: UnboundedSender<Event>,
    stage: Stage,
    /// The speaking part holds on to this one, so this one must not hold on to it, or neither of them would ever end.
    speak: WeakUnboundedSender<speak::Order>,
    inbox: UnboundedReceiver<Order>,
    hands_free: bool,
    button: bool,
    microphone: bool,
    /// Somebody speaks, by our own detector, and since when that has not changed.
    speech: bool,
    since: Instant,
    /// The last words of the computer's own voice, those that would have followed, and when it fell silent.
    said: (String, String, Instant),
    /// The voice is silent until it is known what this sound was, and to the end of the sentence when it was one.
    waits: bool,

    line: Option<Line>,
    /// The last attempt to reach the provider was good.
    reachable: bool,
    shown: bool,
    attempts: u32,
    retry: Option<Instant>,
    /// Trouble that the user knows about. Without a change a lasting one is not tried again.
    told: Option<Fault>,

    sound: VecDeque<i16>,
    /// How much of `sound` the provider has.
    given: usize,
    /// The provider gets the sound.
    flowing: bool,
    /// Power of the loudest syllable of this sentence, and what it usually is.
    loudest: f32,
    usual: f32,
    power: f32,

    turn: u64,
    /// Something was reported about this turn.
    begun: bool,
    /// There are words in it, and not the computer's own.
    words: bool,
    /// When somebody began to speak, and not after the button was pressed.
    began: Option<Instant>,
    /// The text that was reported as probably complete.
    probably: Option<String>,
    /// The provider thinks so too.
    eager: bool,
    end: End,
    /// What the provider has closed of the sentence although it goes on.
    parts: Vec<String>,
    held: Instant,
    text: String,
}

impl Listening {
    pub fn new(settings: Settings, out: UnboundedSender<Event>, stage: Stage, speak: WeakUnboundedSender<speak::Order>, inbox: UnboundedReceiver<Order>) -> Self {
        Self {
            settings, out, stage, speak, inbox, hands_free: false, button: false, microphone: false, speech: false, since: Instant::now(), said: (String::new(), String::new(), Instant::now()), waits: false,
            line: None, reachable: false, shown: false, attempts: 0, retry: None, told: None, sound: VecDeque::new(), given: 0, flowing: false, loudest: 0.0, usual: 0.0, power: 0.0,
            turn: 1, begun: false, words: false, began: None, probably: None, eager: false, end: End::Open, parts: Vec::new(), held: Instant::now(), text: String::new(),
        }
    }

    pub async fn run(mut self) {
        loop {
            let clock = self.line.is_some() || self.waits || self.flowing || self.end != End::Open || (self.hands_free && !self.reachable);
            tokio::select! {
                order = self.inbox.recv() => match order { Some(order) => self.obey(order), None => return },
                news = async { match &mut self.line { Some(line) => line.wire.next().await, None => std::future::pending().await } } => self.news(news),
                () = sleep(Duration::from_millis(40)), if clock => {}
            }
            self.mind();
        }
    }

    fn tell(&self, event: Event) { let _ = self.out.send(event); }

    fn wanted(&self) -> bool { self.hands_free || self.button || self.end != End::Open }

    /// A sentence is in the making.
    fn busy(&self) -> bool { self.begun || self.flowing || self.button || self.end != End::Open }

    fn blocked(&self) -> bool { self.told.as_ref().is_some_and(Fault::lasting) }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Listen(on) => {
                if on == self.hands_free { return; }
                self.hands_free = on;
                self.unblock();
                if on { self.since = Instant::now(); self.stage.tell(stage::Order::Microphone(true)); self.connect(); }
                else if !self.button && self.end == End::Open { self.over(String::new()); self.line = None; }
            }
            Order::Talk(true) => {
                if self.button { return; }
                // Pressed again before the last sentence was ready: it goes on.
                let on = std::mem::replace(&mut self.end, End::Open) != End::Open || self.begun || (self.speech && self.hands_free);
                (self.button, self.flowing, self.loudest, self.began) = (true, true, 0.0, None);
                self.resumed();
                self.hush();
                self.unblock();
                self.stage.tell(stage::Order::Microphone(true));
                if self.line.as_ref().is_some_and(|l| l.ending != Ending::Button || l.old) { self.line = None; }
                if !on { self.keep(RATE / 5); }
                self.connect();
            }
            Order::Talk(false) => if std::mem::take(&mut self.button) { (self.end, self.since) = (End::Until(Instant::now() + LATE), Instant::now()); },
            Order::Change(new) => {
                let line = |s: &Settings| (s.provider, s.key.clone(), s.language.clone(), s.base_url.clone());
                let changed = line(&new) != line(&self.settings);
                self.settings = new;
                if changed { self.unblock(); if let Some(line) = &mut self.line { line.old = true; } }
            }
            Order::Microphone(on) => { self.microphone = on; if !on { self.speech = false; } }
            Order::Speech(on) => {
                (self.speech, self.since) = (on, Instant::now());
                if on && !self.busy() { self.began = Some(self.since); }
                // The sound thread has made the voice wait already.
                self.waits |= on;
                if on && !self.eager { self.resumed(); }
                if on && self.hands_free { self.flowing = true; self.retry = None; }
            }
            Order::Sound(sound) => self.hear(&sound),
            Order::Said(text, next) => {
                if let Some(line) = &mut self.line && let Some(m) = line.codec.said(&text) { line.wire.send(m); }
                self.said = (text, next, Instant::now());
            }
        }
    }

    /// Something has changed that can end a lasting trouble.
    fn unblock(&mut self) { (self.told, self.retry, self.attempts) = (None, None, 0); }

    /// Opens the connection, if there is none and it may be tried.
    fn connect(&mut self) {
        if self.line.is_some() || !self.wanted() || self.blocked() || self.retry.is_some_and(|t| Instant::now() < t) { return; }
        if self.settings.key.trim().is_empty() { return self.fail(Fault::new(Trouble::NoKey, "no key for listening"), Duration::ZERO); }
        let ending = if self.button || self.end != End::Open { Ending::Button } else { Ending::Provider };
        let mut codec = provider::listener(&self.settings, ending);
        codec.said(&self.said.0);
        let wire = Wire::open(&provider::base(&self.settings), codec.request());
        for m in codec.hello() { wire.send(m); }
        let (rate, now) = ((codec.rate() != RATE as u32).then(|| Resampler::new(RATE as u32, codec.rate())), Instant::now());
        self.line = Some(Line { wire, codec, ending, born: now, open: false, sent: now, rate, old: false });
        // The new connection knows nothing of a sentence that has begun, so it gets its sound once more.
        if self.busy() { self.given = 0; }
        if let End::Asked(_) = self.end { (self.end, self.flowing) = (End::Until(now), true); }
        self.flow();
    }

    fn news(&mut self, news: Incoming) {
        match news {
            Incoming::Open => {
                if let Some(line) = &mut self.line { line.open = true; }
                // The provider gets the sound only now, so its time begins now.
                if let End::Asked(at) = &mut self.end { *at = Instant::now(); }
                self.reachable = true;
            }
            Incoming::Message(message) => {
                let heard = self.line.as_mut().map(|l| l.codec.read(message)).unwrap_or_default();
                for heard in heard { self.heard(heard); }
            }
            Incoming::Closed(code, reason) => {
                let Some(line) = self.line.take() else { return };
                let fault = line.codec.closed(code, &reason);
                // No connection lives for ever. This one is replaced when it is needed.
                if !self.busy() && line.open && !fault.lasting() { return; }
                self.lost(line, fault);
            }
            Incoming::Failed(fault) => if let Some(line) = self.line.take() { self.lost(line, fault); },
        }
    }

    fn lost(&mut self, line: Line, fault: Fault) {
        // A trouble with the old settings says nothing about the new ones.
        if !line.old { self.fail(fault, if line.open { Duration::ZERO } else { line.born.elapsed() }); }
    }

    /// `took` is what the user has waited for this.
    fn fail(&mut self, fault: Fault, took: Duration) {
        self.line = None;
        self.reachable = false;
        let wait = fault.wait.unwrap_or(Duration::from_millis([0, 400, 1000, 2000, 4000, 8000, 15000][self.attempts.min(6) as usize])).min(AWAY);
        self.attempts += 1;
        self.retry = Some(Instant::now() + wait);
        // A short interruption is nobody's business.
        if (fault.lasting() || self.attempts > 1 || took > Duration::from_secs(2)) && self.told.as_ref().is_none_or(|t| t.what != fault.what) {
            self.tell(provider::trouble(&fault, &self.settings));
            self.told = Some(fault);
        }
    }

    fn heard(&mut self, heard: Heard) {
        // An open connection alone proves nothing, some refuse only then.
        if !matches!(heard, Heard::Fault(_) | Heard::Warning(_)) { (self.attempts, self.told) = (0, None); }
        match heard {
            Heard::Draft { text, settled, user } => {
                if !self.begun && (text.is_empty() || !self.meant(user)) { return; }
                let all = self.with(&text);
                let before = all.chars().count() - text.chars().count();
                if self.begun && all == self.text { return; }
                if !self.eager && self.speech { self.resumed(); }
                self.begun = true;
                // The words of a slow provider can come after everything was quiet. Their sentence needs an end as well.
                if self.end == End::Open { self.flowing |= self.hands_free; }
                self.text = all.clone();
                if !self.own(&all) { self.hush(); self.tell(Event::Heard { turn: self.turn, text: all, settled: before + settled }); }
            }
            Heard::Eager(text) => {
                // While the button is held, only the button ends the sentence.
                if text.trim().is_empty() || self.button || self.end != End::Open { return; }
                self.eager = true;
                self.probably(self.with(&text));
            }
            Heard::Resumed => self.resumed(),
            Heard::Done { text, user } => {
                let ours = self.meant(user);
                // From now on it would take only this voice for the user.
                if ours && !user && let Some(line) = &mut self.line { line.old = true; }
                // With noise, or when it takes the voice for somebody else's, it ends a sentence at a breath. The parts are joined again.
                let on = self.speech || (!user && self.quiet() < SURE);
                if self.button || (ours && on && self.end == End::Open && self.hands_free) {
                    if !text.is_empty() { self.parts.push(text); self.text = self.with(""); self.begun = true; }
                    (self.held, self.eager) = (Instant::now(), false);
                    return self.keep(AFTER);
                }
                self.over(if ours { self.with(&text) } else { String::new() });
            }
            Heard::Nothing => if matches!(self.end, End::Asked(_)) { self.over(self.text.clone()); },
            Heard::Warning(fault) => eprintln!("listening: {}", fault.detail),
            Heard::Fault(fault) => if let Some(line) = self.line.take() { self.lost(line, fault); },
        }
    }

    fn probably(&mut self, text: String) {
        self.begun = true;
        self.text = text.clone();
        if self.probably.as_ref().is_some_and(|told| same(told, &text)) { return; }
        let on = self.eager;
        self.resumed();
        (self.eager, self.probably) = (on, Some(text.clone()));
        if !self.own(&text) { self.hush(); self.tell(Event::Probably { turn: self.turn, text }); }
    }

    /// The user really says something, so the voice is silent to the end of his sentence. The rest of what it was saying is not wanted any more.
    fn hush(&mut self) {
        if std::mem::replace(&mut self.words, true) { return; }
        self.waits = true;
        for order in [speak::Order::Wait(self.stage.hush()), speak::Order::Forget] { self.tell_voice(order); }
    }

    fn go_on(&mut self) { if std::mem::take(&mut self.waits) { self.tell_voice(speak::Order::GoOn); } }

    fn tell_voice(&self, order: speak::Order) { if let Some(s) = self.speak.upgrade() { let _ = s.send(order); } }

    fn resumed(&mut self) {
        self.eager = false;
        if self.probably.take().is_some_and(|told| !self.own(&told)) { self.tell(Event::Resumed { turn: self.turn }); }
    }

    /// Whether this is what the computer has just said itself. The canceller takes its voice away, but not in every room and not
    /// at every moment, and no word of an answer may ever count as an order.
    fn own(&self, text: &str) -> bool { self.began.is_some_and(|t| t <= self.said.2 + ROOM) && echo(text, &self.said.0, &self.said.1) }

    fn with(&self, text: &str) -> String {
        self.parts.iter().map(|p| p.trim_end_matches("...").trim_end_matches('…')).chain([text]).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// How long nobody has spoken.
    fn quiet(&self) -> Duration { if self.speech { Duration::ZERO } else { self.since.elapsed() } }

    /// Fish Audio keeps to the first voice of a connection, so that a television gives no orders. But a second person who speaks
    /// just as loud into the same microphone is meant to be heard.
    fn meant(&self, user: bool) -> bool { user || self.loudest > if self.usual > 0.0 { self.usual * 0.25 } else { CLEAR } }

    /// The sentence is over, and everything is as before its first word.
    fn over(&mut self, text: String) {
        let own = self.own(&text);
        // The provider could take that voice for the user's from now on.
        if own && let Some(line) = &mut self.line { line.old = true; }
        if !text.is_empty() && !own && self.loudest > 0.0 { self.usual = if self.usual == 0.0 { self.loudest } else { self.usual + (self.loudest - self.usual) * 0.3 }; }
        self.loudest = 0.0;
        if self.probably.as_ref().is_some_and(|told| !same(told, &text)) { self.resumed(); }
        let asked = std::mem::replace(&mut self.end, End::Open) != End::Open;
        if self.begun || asked || !text.is_empty() {
            if !own && !text.is_empty() { self.hush(); }
            self.tell(if own { Event::Own { turn: self.turn, text } } else { Event::Finished { turn: self.turn, text } });
            self.turn += 1;
        }
        self.began = self.speech.then(Instant::now);
        (self.begun, self.words, self.probably, self.eager, self.flowing, self.since) = (false, false, None, false, self.speech && self.hands_free, Instant::now());
        self.parts.clear();
        self.text.clear();
        self.keep(AFTER);
        if !self.hands_free {
            // `microphone` follows when it is closed, so that this is the last thing that is told.
            self.stage.tell(stage::Order::Microphone(false));
            (self.speech, self.given) = (false, 0);
            self.sound.clear();
        }
        if !self.speech { self.go_on(); }
    }

    fn hear(&mut self, sound: &[i16]) {
        if !self.wanted() { return; }
        self.sound.extend(sound);
        if !self.flowing { return self.keep(BEFORE); }
        for part in sound.chunks(RATE / 100) {
            let power = part.iter().map(|s| (*s as f32).powi(2)).sum::<f32>() / part.len() as f32;
            self.power += (power - self.power) * 0.15;
            self.loudest = self.loudest.max(self.power);
            // The last word is out as soon as it is much quieter than the sentence was.
            if let End::Until(at) = &mut self.end && power < self.loudest * 0.005 { *at = Instant::now(); }
        }
        if self.sound.len() > LONGEST { self.keep(LONGEST - RATE); }
        self.flow();
    }

    /// Forgets all but the last samples.
    fn keep(&mut self, count: usize) {
        let gone = self.sound.len().saturating_sub(count);
        self.sound.drain(..gone);
        self.given = self.given.saturating_sub(gone);
    }

    /// Gives the provider what it does not have yet, and tells it when that was all.
    fn flow(&mut self) {
        let (Some(line), true) = (&mut self.line, self.flowing) else { return };
        let last = matches!(self.end, End::Until(at) if Instant::now() >= at);
        while self.given < self.sound.len() && (last || self.sound.len() - self.given >= line.codec.piece()) {
            let next = self.sound.len().min(self.given + RATE / 2);
            let mut part: Vec<i16> = self.sound.range(self.given..next).copied().collect();
            if let Some(rate) = &mut line.rate {
                let mut changed = Vec::with_capacity(part.len() * 2);
                rate.run(&part.iter().map(|s| *s as f32 / 32768.0).collect::<Vec<_>>(), &mut changed);
                part = changed.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
            }
            line.wire.send(line.codec.audio(&part));
            (line.sent, self.given) = (Instant::now(), next);
        }
        if last {
            line.wire.send(line.codec.finish());
            (self.end, self.flowing) = (End::Asked(Instant::now()), self.speech && self.hands_free && line.ending == Ending::Provider);
        }
    }

    /// Everything that depends on the clock.
    fn mind(&mut self) {
        let now = Instant::now();
        let quiet = self.quiet();
        let open = self.line.as_ref().is_some_and(|l| l.open);
        self.flow();
        match self.end {
            // Nobody will answer.
            End::Until(_) | End::Asked(_) if self.blocked() => self.over(String::new()),
            // A sentence of which no word was heard gets no long wait.
            End::Asked(at) if open && now.saturating_duration_since(at) > if self.text.is_empty() { NOTHING / 2 } else { PATIENCE } => {
                // Its answer can still come, and would be a new sentence then.
                if !self.text.is_empty() { self.line = None; }
                self.over(self.text.clone());
            }
            End::Open if open && self.flowing && !self.button => {
                let (ours, guess) = (self.line.as_ref().is_some_and(|l| !l.codec.finds_the_end()), guess(&self.text));
                let sure = if ours { PAUSE } else if self.eager { SURE } else if self.probably.is_some() { guess + AGREED } else { REMIND };
                if (ours || self.begun) && quiet > sure { self.end = End::Until(now); self.flow(); }
                else if !self.begun && quiet > NOTHING { self.flowing = false; }
                else if !self.parts.is_empty() && (quiet > SURE || self.held.elapsed() > HOLD) && self.text == self.with("") { self.over(self.text.clone()); }
                else if !ours && self.begun && !self.eager && quiet > guess { self.probably(self.text.clone()); }
            }
            _ => {}
        }
        if !open && !self.button && self.busy() && quiet > STALE { self.sound.clear(); self.given = 0; self.over(String::new()); }
        if self.blocked() && self.begun && !self.button { self.over(String::new()); }
        if !self.begun && !self.button && self.end == End::Open && self.since.elapsed() > if self.speech { NOISE } else { REST } { self.go_on(); }
        if let Some(line) = &mut self.line {
            // Such a connection is healthy.
            if open && line.born.elapsed() > IDLE / 2 { (self.attempts, self.told) = (0, None); }
            if open && now.saturating_duration_since(line.sent) > Duration::from_secs(5) && let Some(m) = line.codec.idle() { line.wire.send(m); line.sent = now; }
            let waiting = !(self.begun || self.flowing || self.button || self.end != End::Open);
            // From the button back to the open microphone, on to new settings, or nobody has spoken for a while.
            if waiting && (line.old || (open && quiet > IDLE) || (self.hands_free && line.ending == Ending::Button)) {
                if let Some(m) = line.codec.bye() { line.wire.send(m); }
                let again = quiet <= IDLE;
                self.line = None;
                if again { self.connect(); }
            }
        }
        // Somebody speaks, or it is not known yet whether the provider can be reached at all.
        if self.line.is_none() && (self.busy() || (self.hands_free && !self.reachable)) { self.connect(); }
        let on = self.microphone && self.reachable;
        if on != self.shown { self.shown = on; self.tell(Event::Listening(on)); }
    }
}

/// The silence after which a text is probably a whole sentence. The recognisers write dots where somebody stopped in the middle.
fn guess(text: &str) -> Duration {
    if text.ends_with("...") || text.ends_with('…') { REMIND } else if text.ends_with(['.', '!', '?', '؟', '。', '？', '！']) { GUESS } else { GUESS * 2 }
}

/// The same words, whatever is between them.
fn same(a: &str, b: &str) -> bool { plain(a) == plain(b) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{memory::Memory, net::Request};
    use tokio::sync::mpsc::unbounded_channel;

    /// With an open microphone and a connection that says nothing by itself.
    fn listening() -> (Listening, UnboundedReceiver<Event>) {
        let settings = Settings { base_url: Some("http://127.0.0.1:9".into()), ..crate::tests::settings(crate::Provider::Fish) };
        let ((out, events), (orders, inbox), (speak, _)) = (unbounded_channel(), unbounded_channel(), unbounded_channel::<speak::Order>());
        let stage = Stage::start(Box::new(Memory::new(16000)), Default::default(), unbounded_channel().0, orders, speak.clone()).unwrap();
        let line = Line { wire: Wire::open("http://127.0.0.1:9", Request::new("", vec![])), codec: provider::listener(&settings, Ending::Provider), ending: Ending::Provider, born: Instant::now(), open: true, sent: Instant::now(), rate: None, old: false };
        let mut l = Listening::new(settings, out, stage, speak.downgrade(), inbox);
        (l.hands_free, l.reachable, l.line) = (true, true, Some(line));
        (l, events)
    }

    /// `p`robably, `r`esumed, `f`inished, `h`eard, `o`wn.
    fn order(events: &mut UnboundedReceiver<Event>) -> String {
        std::iter::from_fn(|| events.try_recv().ok()).filter_map(|e| Some(match e { Event::Probably { .. } => 'p', Event::Resumed { .. } => 'r', Event::Finished { .. } => 'f', Event::Heard { .. } => 'h', Event::Own { .. } => 'o', _ => return None })).collect()
    }

    fn done(text: &str) -> Heard { Heard::Done { text: text.into(), user: true } }
    fn draft(text: &str) -> Heard { Heard::Draft { text: text.into(), settled: 0, user: true } }

    /// The caller has begun with the probable sentence, and may have stopped everything because it was only "Stop".
    #[tokio::test]
    async fn an_early_end_with_other_words_is_taken_back() {
        let (mut l, mut events) = listening();
        for h in [Heard::Eager("Stop.".into()), done("Stop the music.")] { l.heard(h); }
        assert_eq!(order(&mut events), "prf");
        for h in [Heard::Eager("Stop.".into()), Heard::Eager("Stop the music.".into()), done("stop the music")] { l.heard(h); }
        assert_eq!(order(&mut events), "prpf");
        for h in [Heard::Eager("Stop.".into()), done("Stop")] { l.heard(h); }
        assert_eq!(order(&mut events), "pf");
    }

    #[tokio::test]
    async fn whoever_goes_on_after_the_provider_has_closed_the_sentence_takes_it_back() {
        let (mut l, mut events) = listening();
        l.obey(Order::Speech(true));
        for h in [Heard::Eager("Stop.".into()), done("Stop."), draft("Open the")] { l.heard(h); }
        assert_eq!(order(&mut events), "prh");
        l.heard(done("Open the browser."));
        l.obey(Order::Speech(false));
        l.held -= HOLD;
        l.mind();
        assert_eq!(order(&mut events), "f");
    }

    #[tokio::test]
    async fn the_button_takes_an_early_end_back() {
        let (mut l, mut events) = listening();
        l.heard(Heard::Eager("Stop.".into()));
        l.obey(Order::Talk(true));
        assert_eq!(order(&mut events), "pr");
    }

    /// The voice falls silent as soon as somebody seems to speak, and only then it is known how far it came.
    #[tokio::test]
    async fn the_computer_does_not_listen_to_itself() {
        let (mut l, mut events) = listening();
        let answer = |l: &mut Listening| l.obey(Order::Said("Okay, I've stopped,".into(), " and nothing is running.".into()));
        l.obey(Order::Speech(true));
        answer(&mut l);
        for h in [draft("Okay"), draft("Okay, I've"), draft("Okay, I've stopped."), Heard::Eager("Okay, I've stopped.".into())] { l.heard(h); }
        l.obey(Order::Speech(false));
        l.heard(done("Okay, I've stopped."));
        assert_eq!(order(&mut events), "o");
        // The next words are the user's, even if they are the same.
        l.said.2 -= ROOM * 2;
        l.obey(Order::Speech(true));
        for h in [draft("Okay, I've stopped."), done("Okay, I've stopped.")] { l.obey(Order::Speech(false)); l.heard(h); l.obey(Order::Speech(true)); }
        assert_eq!(order(&mut events), "hf");
        l.obey(Order::Speech(false));

        // Somebody who interrupts it says something else, and what began as an echo can go on as a request.
        l.obey(Order::Speech(true));
        answer(&mut l);
        for h in [draft("Stopped"), draft("Stop the music"), Heard::Eager("Stop the music.".into())] { l.heard(h); }
        l.obey(Order::Speech(false));
        l.heard(done("Stop the music."));
        assert_eq!(order(&mut events), "hpf");
        // An answer that comes a moment after the last word is meant.
        answer(&mut l);
        l.said.2 -= ROOM * 2;
        l.obey(Order::Speech(true));
        l.heard(draft("stopped"));
        l.obey(Order::Speech(false));
        l.heard(done("Stopped."));
        assert_eq!(order(&mut events), "hf");
    }

    /// It would stay open forever otherwise, and so would the connection.
    #[tokio::test]
    async fn a_sentence_whose_first_word_comes_late_still_ends() {
        let (mut l, mut events) = listening();
        l.heard(draft("Open it."));
        for _ in 0..350 { l.mind(); sleep(Duration::from_millis(20)).await; if l.turn > 1 { break; } }
        assert_eq!(order(&mut events), "hpf");
    }
}
