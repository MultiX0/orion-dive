//! The thread between the devices and the rest. It hears without the computer's own voice, notices when somebody speaks, plays
//! the answers and knows how far they have been heard.

use std::{any::Any, collections::VecDeque, sync::{Arc, Mutex, atomic::{AtomicU32, AtomicU64, Ordering}, mpsc}, thread::{self, Thread}, time::{Duration, Instant}};

use rtrb::{Consumer, Producer, RingBuffer};
use tokio::sync::mpsc::UnboundedSender;

use crate::{Event, Trouble, ear::{Ear, FRAME, RATE, mean, power}, listen, net::Fault, provider::VOICE_RATE, resample::Resampler, sound::Devices, speak};

/// Sound that waits in front of the speaker. It bridges moments in which this thread does not get its turn.
const LEAD: Duration = Duration::from_millis(80);
/// Without anything to say, the speaker is closed after this time.
const IDLE: Duration = Duration::from_secs(60);
/// A missing device is looked for this often.
const AGAIN: Duration = Duration::from_secs(2);
/// A device that does not move for so long has died without a word.
const STUCK: Duration = Duration::from_secs(3);
const LEVEL: Duration = Duration::from_millis(33);

pub enum Order {
    Microphone(bool),
    /// The speaker is needed soon.
    Speaker,
    /// Which devices to use.
    Names(String, String),
    /// Sound of an answer. `round` is the hush that came before it began.
    Play { id: u64, round: u32, sound: Vec<i16>, end: bool },
    Stop,
}

/// The way to the thread.
#[derive(Clone)]
pub struct Stage {
    orders: mpsc::Sender<Order>,
    thread: Thread,
    hush: Arc<Hush>,
}

/// Silence on demand, without a detour through a queue: how often it was asked for, and what the thread has cleared since.
#[derive(Default)]
struct Hush { asked: AtomicU32, done: AtomicU32 }

impl Hush { fn on(&self) -> bool { self.asked.load(Ordering::SeqCst) != self.done.load(Ordering::SeqCst) } }

impl Stage {
    pub fn start(devices: Box<dyn Devices>, names: (String, String), out: UnboundedSender<Event>, listen: UnboundedSender<listen::Order>, speak: UnboundedSender<speak::Order>) -> std::io::Result<Self> {
        let (orders, inbox) = mpsc::channel();
        let hush = Arc::<Hush>::default();
        let shared = hush.clone();
        let handle = thread::Builder::new().name("sound".into()).spawn(move || Worker {
            devices, inbox, hush: shared, out, listen, speak, names, wanted: false, microphone: None, speaker: None, needed: None, retry: [None; 2], told: [None; 2], ear: Ear::new(), clips: VecDeque::new(),
            due: VecDeque::new(), speaking: false, heard: Meter::default(), said: Meter::default(), next_level: Instant::now(), shown: false,
        }.run())?;
        Ok(Self { orders, thread: handle.thread().clone(), hush })
    }

    pub fn tell(&self, order: Order) { let _ = self.orders.send(order); self.thread.unpark(); }

    /// Silence from the next piece of sound on. The returned number belongs to everything that is said afterwards.
    pub fn hush(&self) -> u32 { let round = self.hush.asked.fetch_add(1, Ordering::SeqCst) + 1; self.thread.unpark(); round }
}

struct Microphone {
    _keep: Box<dyn Any>,
    ring: Consumer<f32>,
    rate: Resampler,
    lost: Arc<Mutex<Option<Fault>>>,
    last: Instant,
    rest: Vec<f32>,
}

struct Speaker {
    _keep: Box<dyn Any>,
    rate: u32,
    ring: Producer<f32>,
    size: usize,
    echo: Consumer<f32>,
    up: Resampler,
    down: Resampler,
    beat: Arc<Beat>,
    lost: Arc<Mutex<Option<Fault>>>,
    last: Instant,
    /// Samples given to the ring so far, and which place of which answer that was.
    given: u64,
    marks: VecDeque<(u64, u64, usize)>,
    rest: Vec<f32>,
}

/// What the speaker's thread tells.
#[derive(Default)]
struct Beat { played: AtomicU64, delay: AtomicU32 }

struct Clip { id: u64, round: u32, sound: Vec<i16>, given: usize, played: usize, end: bool }

struct Worker {
    devices: Box<dyn Devices>,
    inbox: mpsc::Receiver<Order>,
    hush: Arc<Hush>,
    out: UnboundedSender<Event>,
    listen: UnboundedSender<listen::Order>,
    speak: UnboundedSender<speak::Order>,
    names: (String, String),
    wanted: bool,
    microphone: Option<Microphone>,
    speaker: Option<Speaker>,
    /// When the speaker was needed last.
    needed: Option<Instant>,
    /// For the microphone and the speaker: when to try again, and the trouble that the user knows about.
    retry: [Option<Instant>; 2],
    told: [Option<Trouble>; 2],
    ear: Ear,
    clips: VecDeque<Clip>,
    /// Played places on their way to the ear.
    due: VecDeque<(Instant, u64, usize)>,
    speaking: bool,
    heard: Meter,
    said: Meter,
    next_level: Instant,
    shown: bool,
}

impl Worker {
    fn run(mut self) {
        loop {
            loop {
                match self.inbox.try_recv() {
                    Ok(Order::Stop) | Err(mpsc::TryRecvError::Disconnected) => return,
                    Ok(order) => self.obey(order),
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            let now = Instant::now();
            self.silence();
            self.devices(now);
            self.listen_in(now);
            self.play(now);
            self.level(now);
            // The devices wake this thread as well.
            let busy = self.microphone.is_some() || self.speaker.is_some();
            thread::park_timeout(if busy { Duration::from_millis(15) } else if self.wanted { Duration::from_millis(500) } else { Duration::from_secs(60) });
        }
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Microphone(on) => {
                self.wanted = on;
                self.retry[0] = None;
                if !on { self.told[0] = None; self.close_microphone(); let _ = self.listen.send(listen::Order::Microphone(false)); }
            }
            Order::Speaker => { self.needed = Some(Instant::now()); self.retry[1] = None; }
            Order::Names(input, output) => {
                if input != self.names.0 { self.close_microphone(); self.retry[0] = None; }
                if output != self.names.1 { self.close_speaker(); self.retry[1] = None; }
                self.names = (input, output);
            }
            Order::Play { id, round, mut sound, end } => {
                if round != self.hush.asked.load(Ordering::SeqCst) { return; }
                if self.clips.is_empty() { self.retry[1] = None; }
                // The filter needs a little more to let the last sample out.
                if end { sound.resize(sound.len() + VOICE_RATE as usize / 100, 0); }
                match self.clips.iter_mut().find(|c| c.id == id) {
                    Some(clip) => { clip.sound.extend(sound); clip.end |= end; }
                    None => self.clips.push_back(Clip { id, round, sound, given: 0, played: 0, end }),
                }
            }
            Order::Stop => {}
        }
    }

    /// After a hush: forgets what was not played, and lets the speaker go on as soon as it has emptied its ring.
    fn silence(&mut self) {
        let asked = self.hush.asked.load(Ordering::SeqCst);
        if asked == self.hush.done.load(Ordering::SeqCst) { return; }
        self.clips.retain(|c| c.round == asked);
        self.due.clear();
        if let Some(s) = &mut self.speaker {
            s.marks.clear();
            if s.ring.slots() < s.size { return; }
            s.given = s.beat.played.load(Ordering::SeqCst);
            s.up = Resampler::new(VOICE_RATE, s.rate);
        }
        self.hush.done.store(asked, Ordering::SeqCst);
    }

    /// Opens what is needed, closes what is not, and replaces what was lost.
    fn devices(&mut self, now: Instant) {
        let gone = |lost: &Mutex<Option<Fault>>, last: Instant| lost.lock().unwrap().is_some() || now.saturating_duration_since(last) > STUCK;
        if self.microphone.as_ref().is_some_and(|m| gone(&m.lost, m.last)) { self.close_microphone(); }
        if self.speaker.as_ref().is_some_and(|s| gone(&s.lost, s.last)) { self.close_speaker(); }
        if self.wanted && self.microphone.is_none() && self.retry[0].is_none_or(|t| now >= t) {
            match self.open_microphone(now) {
                Ok(m) => { self.microphone = Some(m); self.told[0] = None; self.ear.moved(); let _ = self.listen.send(listen::Order::Microphone(true)); }
                Err(fault) => { self.retry[0] = Some(now + AGAIN); self.trouble(0, fault); let _ = self.listen.send(listen::Order::Microphone(false)); }
            }
        }
        if !self.clips.is_empty() { self.needed = Some(now); }
        match (&self.speaker, self.needed) {
            (Some(_), Some(last)) if now - last > IDLE => { self.close_speaker(); self.needed = None; }
            (None, Some(last)) if now - last < IDLE && self.retry[1].is_none_or(|t| now >= t) => match self.open_speaker(now) {
                Ok(s) => { self.speaker = Some(s); self.told[1] = None; self.ear.moved(); }
                Err(fault) => {
                    self.retry[1] = Some(now + AGAIN);
                    self.trouble(1, fault);
                    // Nobody can hear these. The next answer tries again.
                    if !self.clips.is_empty() { self.clips.clear(); self.needed = None; let _ = self.speak.send(speak::Order::NoSpeaker); }
                }
            },
            _ => {}
        }
    }

    fn trouble(&mut self, device: usize, fault: Fault) {
        if self.told[device].replace(fault.what) == Some(fault.what) { return; }
        let _ = self.out.send(Event::Trouble { place: ["microphone", "speaker"][device], what: fault.what, detail: fault.detail });
    }

    fn open_microphone(&mut self, now: Instant) -> Result<Microphone, Fault> {
        let (mut into, ring) = RingBuffer::new(192_000);
        let (flag, worker) = (Arc::new(Mutex::new(None)), thread::current());
        let set = flag.clone();
        let open = self.devices.microphone(&self.names.0, Box::new(move |sound| {
            for v in sound { let _ = into.push(*v); }
            worker.unpark();
        }), Box::new(move |fault| *set.lock().unwrap() = Some(fault)))?;
        Ok(Microphone { _keep: open.keep, ring, rate: Resampler::new(open.rate, RATE as u32), lost: flag, last: now, rest: Vec::new() })
    }

    fn open_speaker(&mut self, now: Instant) -> Result<Speaker, Fault> {
        let size = 1 << 16;
        let ((ring, from), (echo_in, echo)) = (RingBuffer::new(size), RingBuffer::new(192_000));
        let (beat, flag, worker) = (Arc::<Beat>::default(), Arc::new(Mutex::new(None)), thread::current());
        let set = flag.clone();
        let mut mouth = Mouth { ring: from, echo: echo_in, hush: self.hush.clone(), beat: beat.clone(), gain: 0.0, last: 0.0, tail: 0.0 };
        let open = self.devices.speaker(&self.names.1, Box::new(move |sound, delay| { mouth.fill(sound, delay); worker.unpark(); }), Box::new(move |fault| *set.lock().unwrap() = Some(fault)))?;
        // An answer that was cut off by the change goes on where it was last heard.
        for clip in &mut self.clips { clip.given = clip.played; }
        Ok(Speaker { _keep: open.keep, rate: open.rate, ring, size, echo, up: Resampler::new(VOICE_RATE, open.rate), down: Resampler::new(open.rate, RATE as u32), beat, lost: flag, last: now, given: 0, marks: VecDeque::new(), rest: Vec::new() })
    }

    fn close_microphone(&mut self) { self.microphone = None; self.speech(false); self.ear.deaf(); }

    fn close_speaker(&mut self) { self.speaker = None; self.due.clear(); }

    /// Takes in what the speaker has played and the microphone has heard since the last time, in this order.
    fn listen_in(&mut self, now: Instant) {
        if let Some(s) = &mut self.speaker {
            let count = s.echo.slots();
            if count > 0 { s.last = now; }
            if let Ok(chunk) = s.echo.read_chunk(count) {
                let (a, b) = chunk.as_slices();
                for part in [a, b] { s.down.run(part, &mut s.rest); }
                chunk.commit_all();
            }
            let whole = s.rest.len() / FRAME * FRAME;
            for frame in s.rest[..whole].chunks_exact(FRAME) {
                self.said.add(mean(frame));
                if self.microphone.is_some() { self.ear.played(frame); }
            }
            s.rest.drain(..whole);
        }
        let Some(m) = &mut self.microphone else { return };
        let count = m.ring.slots();
        if count > 0 { m.last = now; }
        if let Ok(chunk) = m.ring.read_chunk(count) {
            let (a, b) = chunk.as_slices();
            for part in [a, b] { m.rate.run(part, &mut m.rest); }
            chunk.commit_all();
        }
        let whole = m.rest.len() / FRAME * FRAME;
        if whole == 0 { return; }
        let mut sound: Vec<f32> = m.rest.drain(..whole).collect();
        for frame in sound.chunks_exact_mut(FRAME) {
            if self.speaker.is_none() { self.ear.played(&[0.0; FRAME]); }
            self.ear.heard(frame);
            self.heard.add(mean(frame));
            let speech = self.ear.speech();
            if speech != self.speaking { self.speech(speech); }
        }
        let _ = self.listen.send(listen::Order::Sound(sound.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect()));
    }

    fn speech(&mut self, on: bool) {
        if std::mem::replace(&mut self.speaking, on) == on { return; }
        let _ = self.out.send(Event::Speech(on));
        let _ = self.listen.send(listen::Order::Speech(on));
        if !on { return; }
        // Whoever speaks is not talked over. What the speaker still has is thrown away.
        let round = self.hush.asked.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.speak.send(speak::Order::Wait(round));
        self.silence();
        self.needed = Some(Instant::now());
        let _ = self.speak.send(speak::Order::Soon);
    }

    fn play(&mut self, now: Instant) {
        let Some(s) = &mut self.speaker else { return };
        if !self.hush.on() {
            let mut room = (s.rate as usize * LEAD.as_millis() as usize / 1000).saturating_sub(s.size - s.ring.slots());
            for clip in &mut self.clips {
                while room > 0 && clip.given < clip.sound.len() {
                    let next = clip.sound.len().min(clip.given + VOICE_RATE as usize / 100);
                    let (piece, mut ready) = (clip.sound[clip.given..next].iter().map(|v| *v as f32 / 32768.0).collect::<Vec<_>>(), Vec::with_capacity(2048));
                    s.up.run(&piece, &mut ready);
                    for v in &ready { let _ = s.ring.push(*v); }
                    room = room.saturating_sub(ready.len().max(1));
                    s.given += ready.len() as u64;
                    clip.given = next;
                    s.marks.push_back((s.given, clip.id, next));
                }
                if clip.given < clip.sound.len() || !clip.end { break; }
            }
        }
        let (played, delay) = (s.beat.played.load(Ordering::SeqCst), Duration::from_micros(s.beat.delay.load(Ordering::Relaxed) as u64));
        while s.marks.front().is_some_and(|m| m.0 <= played) { let (_, id, place) = s.marks.pop_front().unwrap(); self.due.push_back((now + delay, id, place)); }
        let mut latest = None;
        while self.due.front().is_some_and(|d| d.0 <= now) {
            let (_, id, place) = self.due.pop_front().unwrap();
            while self.clips.front().is_some_and(|c| c.id != id) { self.clips.pop_front(); }
            let Some(clip) = self.clips.front_mut() else { break };
            clip.played = place;
            let end = clip.end && place == clip.sound.len();
            if end { self.clips.pop_front(); }
            latest = Some(speak::Order::Played { id, samples: place, end });
            if end { let _ = self.speak.send(latest.take().unwrap()); }
        }
        if let Some(latest) = latest { let _ = self.speak.send(latest); }
    }

    fn level(&mut self, now: Instant) {
        if now < self.next_level { return; }
        self.next_level = (self.next_level + LEVEL).max(now);
        let active = self.microphone.is_some() || !self.clips.is_empty();
        let (microphone, voice) = (self.heard.show(), self.said.show());
        // One last time, so that nothing stays lit.
        if active || self.shown { let _ = self.out.send(Event::Level { microphone: if active { microphone } else { 0.0 }, voice: if active { voice } else { 0.0 } }); }
        self.shown = active;
    }
}

/// Runs in the speaker's own thread: no lock, no memory, no waiting.
struct Mouth {
    ring: Consumer<f32>,
    echo: Producer<f32>,
    hush: Arc<Hush>,
    beat: Arc<Beat>,
    gain: f32,
    last: f32,
    /// What is left of the wave at which the sound stopped.
    tail: f32,
}

/// Samples of a fade, 8 ms at 48 kHz.
const FADE: f32 = 384.0;

impl Mouth {
    fn fill(&mut self, sound: &mut [f32], delay: Duration) {
        let quiet = self.hush.on();
        let mut played = 0;
        for out in sound.iter_mut() {
            self.gain = if quiet { (self.gain - 1.0 / FADE).max(0.0) } else { (self.gain + 2.0 / FADE).min(1.0) };
            // The sound can stop in the middle of a wave, and go on at once. It is led to zero, a cut would click.
            let fade = |v: f32| if v.abs() < 1e-5 { 0.0 } else { v * 0.985 };
            match if quiet && self.gain == 0.0 { None } else { self.ring.pop().ok() } {
                Some(v) => { self.tail = fade(self.tail); self.last = v * self.gain + self.tail; played += 1; }
                None => { self.tail = fade(self.last); self.last = self.tail; self.gain = 0.0; }
            }
            *out = self.last;
            let _ = self.echo.push(self.last);
        }
        if quiet && self.gain == 0.0 && let Ok(rest) = self.ring.read_chunk(self.ring.slots()) { rest.commit_all(); }
        self.beat.played.fetch_add(played, Ordering::SeqCst);
        self.beat.delay.store(delay.as_micros().min(1_000_000) as u32, Ordering::Relaxed);
    }
}

/// From the power of the sound to a height that is pleasant to look at: up at once, down slowly.
#[derive(Default)]
struct Meter { loudest: f32, level: f32 }

impl Meter {
    fn add(&mut self, power: f32) { self.loudest = self.loudest.max(power); }

    fn show(&mut self) -> f32 {
        let db = 10.0 * std::mem::take(&mut self.loudest).max(power(-100.0)).log10();
        let target = ((db + 52.0) / 40.0).clamp(0.0, 1.0);
        self.level += (target - self.level) * if target > self.level { 0.65 } else { 0.22 };
        if self.level < 0.01 { self.level = 0.0; }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_in_the_sound_does_not_click_wherever_it_begins() {
        for late in [1, 5, 40, 200, 470] {
            let ((mut sound, ring), (echo, _air)) = (RingBuffer::new(4096), RingBuffer::new(4096));
            let mut mouth = Mouth { ring, echo, hush: Arc::default(), beat: Arc::default(), gain: 1.0, last: 0.0, tail: 0.0 };
            // 200 Hz, which stops at the top of a wave.
            let mut wave = (0..).map(|n| (n as f32 * std::f32::consts::TAU / 240.0).sin() * 0.5);
            let mut played = Vec::new();
            for count in [480 - late, 480, 480] {
                for v in wave.by_ref().take(count) { sound.push(v).unwrap(); }
                let mut out = [0.0; 480];
                mouth.fill(&mut out, Duration::ZERO);
                played.extend(out);
            }
            let step = played.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(step < 0.025, "{late} samples: {step}");
        }
    }
}
