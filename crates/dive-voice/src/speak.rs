//! From the pieces of an answer to its sound, and from the sound that was heard back to the characters of the answer.

use std::{collections::VecDeque, time::Duration};

use tokio::{sync::mpsc::{UnboundedReceiver, UnboundedSender}, time::{Instant, sleep}};

use crate::{Event, Settings, Trouble, listen, net::{Fault, Incoming, Wire}, pace::{self, Pace}, provider::{self, Sound, Speaker, VOICE_RATE}, stage::{self, Stage}, text::{AHEAD, Sentence, Splitter, back}};

/// A text that looks complete is spoken after this time, even if more may follow.
const SETTLE: Duration = Duration::from_millis(250);
/// The connection is kept for the next answer. It costs nothing while it is not used.
const IDLE: Duration = Duration::from_secs(90);
/// No sound after this time means that something is wrong.
const PATIENCE: Duration = Duration::from_secs(12);
const ATTEMPTS: u32 = 3;
/// An answer goes on so often after a noise. Where there are more of them, it is better read than heard.
const NOISES: u32 = 2;

pub enum Order {
    Say { id: u64, piece: String, end: bool },
    /// Silence. The number belongs to everything that is said afterwards.
    Hush(u32),
    /// Silence until `GoOn`, because somebody seems to speak. What nobody has heard yet is kept, and so is what is said meanwhile.
    Wait(u32),
    /// Somebody has really spoken. The rest of what he has interrupted is not wanted any more.
    Forget,
    GoOn,
    /// An answer will be needed soon.
    Soon,
    Change(Settings),
    /// From the sound thread: so many samples of this clip have been heard.
    Played { id: u64, samples: usize, end: bool },
    NoSpeaker,
}

struct Answer {
    id: u64,
    /// Its number for the sound thread. An answer that had to be started again has several.
    clip: u64,
    splitter: Splitter,
    text: Vec<char>,
    /// Characters of the answer before `text`.
    from: usize,
    sentences: Vec<Sentence>,
    /// Sentences that the provider has, and those of them whose sound is not complete.
    given: usize,
    owed: usize,
    pace: Pace,
    /// The last piece of the text is there.
    ended: bool,
    /// The provider was told so, and since when it owes us sound.
    closed: bool,
    asked: Option<Instant>,
    /// All sound is there.
    done: bool,
    samples: usize,
    spoken: usize,
    /// As much of it was reported. After an interruption some of it is said once more.
    told: usize,
    /// More of the same answer follows in the next clip.
    more: bool,
    /// Its sound will never be complete.
    cut: bool,
    touched: Instant,
}

/// What nobody has heard yet of an answer.
struct Rest { id: u64, from: usize, told: usize, text: Vec<char>, ended: bool }

struct Line {
    wire: Wire,
    codec: Box<dyn Speaker>,
    open: bool,
    /// Clip that the provider works on.
    clip: Option<u64>,
    used: Instant,
    sent: Instant,
    /// The settings have changed since.
    old: bool,
}

pub struct Speaking {
    settings: Settings,
    out: UnboundedSender<Event>,
    stage: Stage,
    listen: UnboundedSender<listen::Order>,
    inbox: UnboundedReceiver<Order>,
    round: u32,
    answers: VecDeque<Answer>,
    clips: u64,
    line: Option<Line>,
    /// The provider refused what not everybody has.
    plain: bool,
    attempts: u32,
    retry: Option<Instant>,
    told: Option<Fault>,
    /// Characters of the last answers so far. Pieces after the end of a text go on counting there.
    counted: VecDeque<(u64, usize)>,
    /// The rest of this text is not wanted any more.
    dropped: Option<u64>,
    waiting: bool,
    kept: Vec<Rest>,
    /// How often a noise has interrupted this answer.
    noises: (u64, u32),
    speed: f64,
}

impl Speaking {
    pub fn new(settings: Settings, out: UnboundedSender<Event>, stage: Stage, listen: UnboundedSender<listen::Order>, inbox: UnboundedReceiver<Order>) -> Self {
        Self { settings, out, stage, listen, inbox, round: 0, answers: VecDeque::new(), clips: 0, line: None, plain: false, attempts: 0, retry: None, told: None, counted: VecDeque::new(), dropped: None, waiting: false, kept: Vec::new(), noises: (0, 0), speed: pace::USUAL }
    }

    pub async fn run(mut self) {
        loop {
            let clock = !self.answers.is_empty() || self.line.is_some();
            tokio::select! {
                order = self.inbox.recv() => match order { Some(order) => self.obey(order), None => return },
                news = async { match &mut self.line { Some(line) => line.wire.next().await, None => std::future::pending().await } } => self.news(news),
                () = sleep(Duration::from_millis(50)), if clock => {}
            }
            self.mind();
        }
    }

    fn tell(&self, event: Event) { let _ = self.out.send(event); }

    fn blocked(&self) -> bool { self.told.as_ref().is_some_and(Fault::lasting) }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Say { id, piece, end } => self.say(id, &piece, end),
            Order::Hush(round) => {
                self.round = self.round.max(round);
                self.silence();
            }
            Order::Wait(round) => {
                self.round = self.round.max(round);
                self.keep();
            }
            Order::Forget => self.forget(),
            Order::GoOn => self.go_on(),
            Order::Soon => if self.settings.speak { self.stage.tell(stage::Order::Speaker); self.connect(); },
            Order::Change(new) => {
                let line = |s: &Settings| (s.provider, s.key.clone(), s.voice.clone(), s.base_url.clone());
                if line(&new) != line(&self.settings) {
                    (self.told, self.retry, self.attempts, self.plain, self.speed) = (None, None, 0, false, pace::USUAL);
                    // An answer that is being spoken keeps its voice to the end.
                    if let Some(line) = &mut self.line { line.old = true; }
                    if self.line.as_ref().is_some_and(|l| l.clip.is_none()) { self.line = None; }
                }
                self.settings = new;
                if !self.settings.speak { self.silence(); }
            }
            Order::Played { id, samples, end } => self.played(id, samples, end),
            Order::NoSpeaker => self.silence(),
        }
    }

    fn say(&mut self, id: u64, piece: &str, end: bool) {
        let count = piece.chars().count();
        let before = match self.counted.iter_mut().find(|c| c.0 == id) {
            Some(c) => { c.1 += count; c.1 - count }
            None => { self.counted.push_back((id, count)); if self.counted.len() > 16 { self.counted.pop_front(); } 0 }
        };
        if self.dropped == Some(id) { if end { self.dropped = None; } return; }
        self.dropped = None;
        if !self.settings.speak || self.blocked() { if end { self.tell(Event::Silent { id }); } return; }
        if self.waiting {
            match self.kept.last_mut() {
                Some(rest) if rest.id == id => { rest.text.extend(piece.chars()); rest.ended = end; }
                _ if piece.is_empty() => if end { self.tell(Event::Silent { id }); },
                last => {
                    if let Some(rest) = last { rest.ended = true; }
                    self.kept.push(Rest { id, from: before, told: before, text: piece.chars().collect(), ended: end });
                }
            }
            return;
        }
        if self.answers.back().is_none_or(|a| a.id != id || a.ended) {
            if piece.is_empty() { if end && self.answers.back().is_none_or(|a| a.id != id) { self.tell(Event::Silent { id }); } return; }
            // Whoever wrote the last one has given it up, and would block all others.
            if let Some(last) = self.answers.back_mut().filter(|a| !a.ended) {
                last.ended = true;
                for sentence in last.splitter.push("", true) { last.take(sentence); }
            }
            self.add(id, before);
        }
        let Some(answer) = self.answers.back_mut() else { return };
        answer.text.extend(piece.chars());
        (answer.ended, answer.touched) = (end, Instant::now());
        for sentence in answer.splitter.push(piece, end) { answer.take(sentence); }
        self.pump();
    }

    fn add(&mut self, id: u64, from: usize) {
        self.clips += 1;
        self.answers.push_back(Answer {
            id, clip: self.clips, splitter: Splitter::after(from), text: Vec::new(), from, sentences: Vec::new(), given: 0, owed: 0, pace: Pace::new(self.speed), ended: false, closed: false, asked: None, done: false,
            samples: 0, spoken: from, told: from, more: false, cut: false, touched: Instant::now(),
        });
    }

    fn connect(&mut self) {
        if self.line.is_some() || !self.settings.speak || self.blocked() || self.retry.is_some_and(|t| Instant::now() < t) { return; }
        if self.settings.key.trim().is_empty() { return self.fail(Fault::new(Trouble::NoKey, "no key for the voice")); }
        let mut codec = provider::speaker(&self.settings, self.plain);
        let wire = Wire::open(&provider::base(&self.settings), codec.request());
        for m in codec.hello() { wire.send(m); }
        self.line = Some(Line { wire, codec, open: false, clip: None, used: Instant::now(), sent: Instant::now(), old: false });
    }

    /// Gives the provider everything that can be spoken now. One answer after the other.
    fn pump(&mut self) {
        let Some(answer) = self.answers.iter_mut().find(|a| !a.done) else { return };
        if answer.given == answer.sentences.len() && !answer.ended { return; }
        if answer.sentences.is_empty() {
            // Nothing in it can be said.
            answer.done = true;
            self.stage.tell(stage::Order::Play { id: answer.clip, round: self.round, sound: Vec::new(), end: true });
            return self.pump();
        }
        self.connect();
        let (Some(line), Some(answer)) = (&mut self.line, self.answers.iter_mut().find(|a| !a.done)) else { return };
        let mut messages = Vec::new();
        if line.clip != Some(answer.clip) {
            if line.clip.is_some() { return; }
            line.clip = Some(answer.clip);
            messages.extend(line.codec.begin());
        }
        let mut refused = None;
        for sentence in &answer.sentences[answer.given..] {
            match line.codec.sentence(&sentence.text) { Ok(m) => { messages.extend(m); answer.owed += 1; } Err(fault) => refused = Some(fault) }
        }
        if answer.given < answer.sentences.len() { answer.asked = Some(Instant::now()); }
        answer.given = answer.sentences.len();
        if answer.ended && !answer.closed { answer.closed = true; answer.asked = Some(Instant::now()); messages.extend(line.codec.end()); }
        if !messages.is_empty() { (line.used, line.sent) = (Instant::now(), Instant::now()); }
        for m in messages { line.wire.send(m); }
        if let Some(fault) = refused { self.report(fault); }
        self.complete();
    }

    /// For providers that end sentences and not answers.
    fn complete(&mut self) {
        let clip = self.line.as_ref().filter(|l| l.codec.by_sentence()).and_then(|l| l.clip);
        if self.answers.iter().any(|a| Some(a.clip) == clip && a.closed && a.owed == 0) { self.sound(Sound::Done); }
    }

    fn news(&mut self, news: Incoming) {
        match news {
            Incoming::Open => if let Some(line) = &mut self.line { line.open = true; },
            Incoming::Message(message) => {
                let sounds = self.line.as_mut().map(|l| { l.used = Instant::now(); l.codec.read(message) }).unwrap_or_default();
                for sound in sounds { self.sound(sound); }
            }
            Incoming::Closed(code, reason) => {
                let Some(line) = self.line.take() else { return };
                let fault = line.codec.closed(code, &reason);
                // An unused connection may go at any time.
                if line.clip.is_some() || fault.lasting() { self.fail(fault); }
            }
            Incoming::Failed(fault) => {
                let plainer = !self.plain && self.line.as_ref().is_some_and(|l| !l.open && l.codec.plainer(&fault));
                let used = self.line.take().is_none_or(|l| l.clip.is_some() || !l.open);
                if plainer { self.plain = true; self.again(); }
                else if used { self.fail(fault); }
            }
        }
    }

    fn sound(&mut self, sound: Sound) {
        let clip = self.line.as_ref().and_then(|l| l.clip);
        let Some(answer) = self.answers.iter_mut().find(|a| Some(a.clip) == clip) else {
            if let Sound::Fault(fault) = sound { self.fail(fault); }
            return;
        };
        let second = answer.samples as f64 / VOICE_RATE as f64;
        match sound {
            Sound::Audio(sound) => {
                answer.samples += sound.len();
                answer.asked = Some(Instant::now());
                (self.attempts, self.told) = (0, None);
                self.stage.tell(stage::Order::Play { id: answer.clip, round: self.round, sound, end: false });
            }
            Sound::Word(word, at) => answer.pace.word(&word, at),
            Sound::Sentences(count) => {
                answer.pace.sentences(count, second);
                answer.owed = answer.owed.saturating_sub(count);
                self.complete();
            }
            Sound::Done => {
                answer.pace.finish(second);
                answer.done = true;
                if let Some(speed) = answer.pace.speed() { self.speed = speed.clamp(pace::USUAL / 2.0, pace::USUAL * 2.0); }
                self.stage.tell(stage::Order::Play { id: answer.clip, round: self.round, sound: Vec::new(), end: true });
                if let Some(line) = &mut self.line { line.clip = None; }
                if self.line.as_ref().is_some_and(|l| l.old) { self.line = None; }
                self.pump();
            }
            Sound::Send(message) => if let Some(line) = &mut self.line { line.wire.send(message); },
            Sound::Fault(fault) => { self.line = None; self.fail(fault); }
        }
    }

    fn report(&mut self, fault: Fault) {
        if self.told.as_ref().is_some_and(|t| t.what == fault.what) { return; }
        self.tell(provider::trouble(&fault, &self.settings));
        self.told = Some(fault);
    }

    fn fail(&mut self, fault: Fault) {
        self.line = None;
        self.attempts += 1;
        self.retry = Some(Instant::now() + fault.wait.unwrap_or(Duration::from_millis(300) * (self.attempts - 1)).min(Duration::from_secs(5)));
        // While nobody waits for the voice, its trouble is not worth a word.
        if self.answers.iter().all(|a| a.done) { return; }
        if !fault.lasting() && fault.what != Trouble::Other && self.attempts < ATTEMPTS { return self.again(); }
        self.report(fault);
        self.attempts = 0;
        if let Some(last) = self.answers.back().filter(|a| !a.ended) { self.dropped = Some(last.id); }
        for lost in self.answers.iter_mut().filter(|a| !a.done) {
            (lost.done, lost.ended, lost.cut) = (true, true, true);
            self.stage.tell(stage::Order::Play { id: lost.clip, round: self.round, sound: Vec::new(), end: true });
        }
    }

    /// The connection is gone in the middle of an answer. What has not been turned into sound is asked for once more.
    fn again(&mut self) {
        let Some(at) = self.answers.iter().position(|a| !a.done) else { return };
        let answer = &mut self.answers[at];
        if answer.samples == 0 { (answer.given, answer.owed, answer.closed, answer.asked) = (0, 0, false, None); return self.pump(); }
        // One clip ends with the sound that is there, a new one begins with the next sentence.
        let reached = answer.pace.reached(answer.samples as f64 / VOICE_RATE as f64);
        let next = answer.sentences.partition_point(|s| s.map.first().is_some_and(|m| *m <= reached));
        let rest = answer.sentences.split_off(next);
        (answer.done, answer.more) = (true, !rest.is_empty() || !answer.ended);
        let (id, ended, clip, told) = (answer.id, answer.ended, answer.clip, answer.told);
        let splitter = std::mem::take(&mut answer.splitter);
        let text = if answer.more { answer.text.split_off(reached.saturating_sub(answer.from).min(answer.text.len())) } else { Vec::new() };
        self.stage.tell(stage::Order::Play { id: clip, round: self.round, sound: Vec::new(), end: true });
        if !self.answers[at].more { return self.pump(); }
        self.clips += 1;
        let mut new = Answer { id, clip: self.clips, splitter, text, from: reached, sentences: Vec::new(), given: 0, owed: 0, pace: Pace::new(self.speed), ended, closed: false, asked: None, done: false, samples: 0, spoken: reached, told, more: false, cut: false, touched: Instant::now() };
        for sentence in rest { new.take(sentence); }
        self.answers.insert(at + 1, new);
        self.pump();
    }

    fn played(&mut self, clip: u64, samples: usize, end: bool) {
        while self.answers.front().is_some_and(|a| a.clip < clip) { self.leave(); }
        let Some(answer) = self.answers.front_mut().filter(|a| a.clip == clip) else { return };
        let total = answer.from + answer.text.len();
        let reached = match answer.samples {
            _ if end && !answer.more && !answer.cut => total,
            0 => answer.spoken,
            _ => answer.pace.reached(samples as f64 / VOICE_RATE as f64),
        };
        if reached > answer.spoken {
            answer.spoken = reached;
            let (id, new) = (answer.id, reached > answer.told);
            answer.told = answer.told.max(reached);
            if new { self.tell(Event::Spoken { id, characters: reached }); }
        }
        if end { self.leave(); }
    }

    /// The oldest answer has been heard, or will not be.
    fn leave(&mut self) {
        let Some(answer) = self.answers.pop_front() else { return };
        self.said(&answer);
        if !answer.more { self.tell(Event::Silent { id: answer.id }); }
    }

    /// The listener has to know what was heard of it. Returns how many characters that are.
    fn said(&self, answer: &Answer) -> usize {
        let (spoken, rest) = answer.text.split_at(answer.spoken.saturating_sub(answer.from).min(answer.text.len()));
        if !spoken.is_empty() { let _ = self.listen.send(listen::Order::Said(spoken.iter().collect(), rest.iter().take(AHEAD).collect())); }
        spoken.len()
    }

    /// Silent, but nothing is given up.
    fn keep(&mut self) {
        self.waiting = true;
        while let Some(mut answer) = self.answers.pop_front() {
            let heard = self.said(&answer);
            let over = answer.ended && !answer.more && !answer.text[heard..].iter().any(|c| c.is_alphanumeric());
            match self.kept.last_mut().filter(|r| r.id == answer.id) {
                Some(rest) => { rest.text.append(&mut answer.text); rest.ended = answer.ended; }
                None if over || answer.cut => if !answer.more { self.tell(Event::Silent { id: answer.id }); },
                None => {
                    let text = answer.text.split_off(back(&answer.text, heard));
                    self.kept.push(Rest { id: answer.id, from: answer.from + answer.text.len(), told: answer.told, text, ended: answer.ended });
                }
            }
        }
        self.hang_up();
    }

    fn forget(&mut self) {
        if let Some(last) = self.kept.last().filter(|r| !r.ended) { self.dropped = Some(last.id); }
        for rest in std::mem::take(&mut self.kept) { self.tell(Event::Silent { id: rest.id }); }
    }

    fn go_on(&mut self) {
        self.waiting = false;
        let Some(id) = self.kept.first().map(|r| r.id) else { return };
        self.noises = (id, if self.noises.0 == id { self.noises.1 + 1 } else { 1 });
        if self.noises.1 > NOISES { return self.forget(); }
        for rest in std::mem::take(&mut self.kept) {
            self.add(rest.id, rest.from);
            let Some(answer) = self.answers.back_mut() else { return };
            for sentence in answer.splitter.push(&rest.text.iter().collect::<String>(), rest.ended) { answer.take(sentence); }
            (answer.text, answer.told, answer.ended) = (rest.text, rest.told, rest.ended);
        }
        self.pump();
    }

    fn silence(&mut self) {
        self.forget();
        // What has not been written yet of this text is not wanted either.
        if let Some(last) = self.answers.back().filter(|a| !a.ended) { self.dropped = Some(last.id); }
        while !self.answers.is_empty() { self.leave(); }
        self.hang_up();
    }

    /// There is no way to call back a text that the provider is already reading.
    fn hang_up(&mut self) { if self.line.as_ref().is_some_and(|l| l.clip.is_some()) { self.line = None; } }

    fn mind(&mut self) {
        let now = Instant::now();
        if let Some(answer) = self.answers.back_mut() && !answer.ended && now - answer.touched > SETTLE {
            for sentence in answer.splitter.settle() { answer.take(sentence); }
        }
        if self.answers.iter().any(|a| !a.done && a.asked.is_some_and(|t| now - t > PATIENCE) && (a.closed || a.samples == 0)) { self.fail(Fault::new(Trouble::Busy, "the voice does not answer")); }
        if let Some(line) = &mut self.line {
            if line.open && now - line.sent > Duration::from_secs(8) && let Some(m) = line.codec.idle() { line.wire.send(m); line.sent = now; }
            if line.clip.is_none() && now - line.used > IDLE { self.line = None; }
        }
        if self.answers.iter().any(|a| !a.done) { self.pump(); }
    }
}

impl Answer {
    fn take(&mut self, sentence: Sentence) { self.pace.add(&sentence); self.sentences.push(sentence); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Memory;
    use tokio::sync::mpsc::unbounded_channel;

    /// With a service that nobody can reach.
    fn speaking() -> (Speaking, UnboundedReceiver<Event>) {
        let settings = Settings { base_url: Some("http://127.0.0.1:9".into()), ..crate::tests::settings(crate::Provider::Fish) };
        let ((out, events), (orders, inbox), (listen, _)) = (unbounded_channel(), unbounded_channel(), unbounded_channel());
        let stage = Stage::start(Box::new(Memory::new(16000)), Default::default(), unbounded_channel().0, listen.clone(), orders).unwrap();
        (Speaking::new(settings, out, stage, listen, inbox), events)
    }

    fn say(id: u64, piece: &str, end: bool) -> Order { Order::Say { id, piece: piece.into(), end } }
    fn silent(events: &mut UnboundedReceiver<Event>) -> Vec<u64> { std::iter::from_fn(|| events.try_recv().ok()).filter_map(|e| match e { Event::Silent { id } => Some(id), _ => None }).collect() }
    /// What will be said, sentence by sentence.
    fn sentences(s: &Speaking) -> Vec<String> { s.answers.iter().flat_map(|a| a.sentences.iter().map(|s| s.text.trim().to_owned())).collect() }

    #[tokio::test]
    async fn nothing_is_lost_while_it_waits() {
        let (mut s, mut events) = speaking();
        s.obey(say(1, "The folder is open. There are three pictures in it, and ", false));
        // The user has heard it up to the middle of the last word but one.
        (s.answers[0].spoken, s.answers[0].told) = (48, 48);
        s.obey(Order::Wait(1));
        for order in [say(1, "two letters.", true), say(2, "Shall I ", false), say(2, "delete them?", true), say(3, "", true)] { s.obey(order); }
        assert_eq!((sentences(&s), silent(&mut events)), (vec![], vec![3]));
        s.obey(Order::GoOn);
        assert_eq!(sentences(&s), ["There are three pictures in it, and two letters.", "Shall I delete them?"]);
        assert_eq!(s.answers.iter().map(|a| (a.id, a.from, a.told)).collect::<Vec<_>>(), [(1, 20, 48), (2, 0, 0)]);
    }

    #[tokio::test]
    async fn whoever_has_really_spoken_does_not_hear_the_rest() {
        let (mut s, mut events) = speaking();
        s.obey(say(1, "The folder is open. There are", false));
        for order in [Order::Wait(1), Order::Forget, say(1, " three pictures in it.", false), say(1, "", true), say(2, "Closed.", true)] { s.obey(order); }
        assert_eq!(silent(&mut events), [1]);
        s.obey(Order::GoOn);
        assert_eq!(sentences(&s), ["Closed."]);
        // Without a sound nobody is waited for.
        s.obey(say(3, "And that is all.", true));
        assert_eq!(sentences(&s), ["Closed.", "And that is all."]);
    }

    #[tokio::test]
    async fn an_answer_that_is_always_interrupted_is_given_up() {
        let (mut s, mut events) = speaking();
        s.obey(say(1, "The folder is open.", true));
        for n in 1..=3 { assert_eq!((s.answers.len(), silent(&mut events)), (1, vec![]), "{n}"); s.obey(Order::Wait(n)); s.obey(Order::GoOn); }
        assert_eq!((s.answers.len(), silent(&mut events)), (0, vec![1]));
        // The last word was out when the noise came.
        s.obey(say(2, "Done.", true));
        s.answers[0].spoken = 5;
        s.obey(Order::Wait(4));
        assert_eq!((s.kept.len(), silent(&mut events)), (0, vec![2]));
    }
}
