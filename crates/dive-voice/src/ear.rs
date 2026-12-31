//! What the microphone hears without the computer's own voice, and whether somebody is speaking.

use earshot::{Detector, FRAME_SIZE};
use sonora_aec3::{block::Block, block_processor::BlockProcessor, common::BLOCK_SIZE, config::EchoCanceller3Config};

pub const RATE: usize = 16000;
/// 8 ms: two blocks of the canceller, half a frame of the detector.
pub const FRAME: usize = 2 * BLOCK_SIZE;

/// The room goes on after the voice, and the voice after a short pause.
const TAIL: u32 = RATE as u32 / 2;
/// Without a voice for this long there is nothing to take away, and the canceller costs more than everything else here.
const STILL: u32 = 2 * RATE as u32;
/// Until the canceller has heard this much of the voice, a lot of it still gets through.
const LEARNED: u32 = RATE as u32 * 3 / 2;
/// Frames of the detector, 16 ms each: so many without speech are a silence, and so many it needs to get used to a room.
const REST: u32 = 28;
const SETTLE: u32 = 12;

pub struct Ear {
    canceller: BlockProcessor,
    far: Block,
    near: Block,
    linear: Block,
    rumble: Rumble,
    /// Samples since the voice was played last, how long the room still answers, and how much voice the canceller knows.
    still: u32,
    tail: u32,
    learned: u32,
    /// Frames of the voice that wait for their moment at the microphone: those the canceller has got, and those it was spared.
    given: u32,
    spared: u32,
    dice: u32,
    /// The frame that is being filled: the user's part, what a linear filter leaves, and the power of the microphone.
    clean: Vec<f32>,
    first: Vec<f32>,
    before: f32,
    detectors: [Detector; 2],
    /// Power of the microphone in the last frames.
    loud: [f32; 24],
    count: usize,
    /// Power of the noise in the room.
    recent: f32,
    floor: f32,
    /// By how many decibels the linear filter changes the voice. Near 0 it does not find its way through this room.
    helps: f32,
    /// One bit for each of the last frames that sounded like the user.
    user: u8,
    speech: bool,
    rest: u32,
}

impl Ear {
    pub fn new() -> Self {
        let mut tuning = EchoCanceller3Config::default();
        tuning.filter.conservative_initial_phase = true;
        tuning.filter.export_linear_aec_output = true;
        // Slower to believe that the user speaks. Found with a few hundred simulated rooms, like all the numbers here.
        tuning.suppressor.dominant_nearend_detection.enr_threshold = 0.12;
        let (block, frame) = (|| Block::new(1, 1), || Vec::with_capacity(FRAME_SIZE));
        Self {
            canceller: BlockProcessor::new(&tuning, RATE, 1, 1), far: block(), near: block(), linear: block(), rumble: Rumble::default(), still: STILL, tail: 0, learned: 0, given: 0, spared: 0, dice: 1,
            clean: frame(), first: frame(), before: 0.0, detectors: Default::default(), loud: [0.0; 24], count: 0, recent: 0.0, floor: power(-50.0), helps: 0.0, user: 0, speech: false, rest: 0,
        }
    }

    /// 8 ms that the speaker plays. Has to come before the microphone's sound of the same moment.
    pub fn played(&mut self, frame: &[f32]) {
        let sounds = mean(frame) > power(-60.0);
        self.still = if sounds { 0 } else { (self.still + FRAME as u32).min(STILL) };
        if self.still < STILL {
            // The devices give several frames at once. When the voice begins in the middle of them, the silence before it counts,
            // otherwise everything is shifted against the microphone and the canceller has to find its way again.
            for _ in 0..std::mem::take(&mut self.spared) { self.give(&[0.0; FRAME]); }
            self.give(frame);
        } else { self.spared += 1; }
        if sounds { (self.tail, self.learned) = (TAIL, self.learned.saturating_add(FRAME as u32)); return; }
        // What was heard next to the voice does not count for the easier rule that comes after it.
        if self.tail == FRAME as u32 { self.user = 0; }
        self.tail = self.tail.saturating_sub(FRAME as u32);
    }

    fn give(&mut self, frame: &[f32]) {
        for part in frame.chunks_exact(BLOCK_SIZE) {
            // Three times as loud, because it expects the echo to be softer than the voice, and next to a small speaker it is not.
            self.far.view_mut(0, 0).iter_mut().zip(part).for_each(|(to, v)| *to = (v * 3.0 + haze(&mut self.dice)) * 32768.0);
            self.canceller.buffer_render(&self.far);
        }
        self.given += 1;
    }

    /// 8 ms of the microphone. Leaves the user's part of it.
    pub fn heard(&mut self, frame: &mut [f32]) {
        let on = self.still < STILL || self.given > 0;
        self.given = self.given.saturating_sub(1);
        if !on { self.spared = 0; }
        for v in frame.iter_mut() { *v = self.rumble.take(*v + haze(&mut self.dice)); }
        self.before += mean(frame) / 2.0;
        for part in frame.chunks_exact_mut(BLOCK_SIZE) {
            self.near.view_mut(0, 0).iter_mut().zip(&*part).for_each(|(to, v)| *to = v * 32768.0);
            self.linear.view_mut(0, 0).copy_from_slice(self.near.view(0, 0));
            if on { self.canceller.process_capture(false, part.iter().any(|v| v.abs() > 0.99), Some(&mut self.linear), &mut self.near); }
            part.iter_mut().zip(self.near.view(0, 0)).for_each(|(to, v)| *to = v / 32768.0);
            self.first.extend(self.linear.view(0, 0).iter().map(|v| v / 32768.0));
        }
        self.clean.extend_from_slice(frame);
        if self.clean.len() == FRAME_SIZE { self.judge(); }
    }

    /// The devices were opened again, so the way through the room may have a different length. The canceller finds it by itself.
    pub fn moved(&mut self) { self.learned = self.learned.min(LEARNED - RATE as u32); }

    /// The microphone is closed.
    pub fn deaf(&mut self) { (self.speech, self.user, self.count, self.given, self.spared) = (false, 0, 0, 0, 0); }

    pub fn speech(&self) -> bool { self.speech }

    /// The computer's voice is to be heard in the room.
    pub fn voice(&self) -> bool { self.tail > 0 }

    fn judge(&mut self) {
        let [sure, speech] = [(0, &self.clean), (1, &self.first)].map(|(i, frame)| self.detectors[i].predict(&frame[..]).as_f32());
        let (clean, first, before) = (mean(&self.clean), mean(&self.first), std::mem::take(&mut self.before));
        self.clean.clear();
        self.first.clear();
        self.loud[self.count % self.loud.len()] = before;
        self.count += 1;
        self.recent += (first - self.recent) * 0.3;
        self.floor = (self.floor * 1.004).min(self.recent).max(power(-90.0));
        // What the canceller leaves of the voice sounds like speech too. It is told from the user by its power: against what went
        // in, more carefully as long as the canceller is not good at this room, and against the noise.
        let loudest = self.loud.iter().fold(0.0, |a: f32, b| a.max(*b));
        let least = if !self.voice() { power(-70.0) } else {
            if before > self.floor * 10.0 { self.helps += (10.0 * (first / before).max(1e-3).log10() - self.helps) * 0.01; }
            let share = if self.learned < LEARNED { power(-8.0) } else if self.helps > -2.0 { power(-10.0) } else { power(-20.0) };
            (loudest * share).max(self.floor * power(8.0))
        };
        self.user = self.user << 1 | (sure > 0.5 && speech > 0.5 && clean > least) as u8;
        if self.speech {
            self.rest = if sure > 0.35 { 0 } else { self.rest + 1 };
            self.speech = self.rest < REST;
        } else {
            (self.speech, self.rest) = (self.count > SETTLE as usize && self.user.count_ones() >= if self.voice() { 5 } else { 3 }, 0);
        }
    }
}

/// Takes away what is below every voice, from 90 Hz down.
#[derive(Default)]
struct Rumble { x: [f32; 2], y: [f32; 2] }

impl Rumble {
    fn take(&mut self, v: f32) -> f32 {
        const B: f32 = 0.975_318;
        const A: [f32; 2] = [-1.950_027, 0.951_245];
        let out = B * (v - 2.0 * self.x[0] + self.x[1]) - A[0] * self.y[0] - A[1] * self.y[1];
        (self.x, self.y) = ([v, self.x[0]], [out, self.y[0]]);
        out
    }
}

/// Half of the last bit of a sound card. Without it silence decays in the filters to numbers so small that a processor needs
/// twenty times as long for them.
fn haze(dice: &mut u32) -> f32 {
    *dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*dice >> 16) as f32 / 65536.0 - 0.5) / 32768.0
}

pub fn mean(sound: &[f32]) -> f32 { sound.iter().map(|v| v * v).sum::<f32>() / sound.len().max(1) as f32 }

/// Decibels as a factor for power.
pub fn power(db: f32) -> f32 { 10f32.powf(db / 10.0) }

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(name: &str) -> Vec<f32> {
        std::fs::read(format!("{}/tests/speech/{name}.ul", env!("CARGO_MANIFEST_DIR"))).unwrap().iter().map(|b| {
            let b = !*b as i32;
            let v = ((((b & 15) << 3) + 132) << ((b >> 4) & 7)) - 132;
            (if b & 0x80 != 0 { -v } else { v }) as f32 / 32768.0
        }).collect()
    }

    struct Dice(u32);
    impl Dice { fn roll(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; (self.0 >> 8) as f32 / 8388608.0 - 1.0 } }

    /// Power of the louder half of the sound.
    fn loudness(sound: &[f32]) -> f32 {
        let mut frames: Vec<f32> = sound.chunks(FRAME).map(mean).collect();
        frames.sort_by(f32::total_cmp);
        let loud = &frames[frames.len() / 2..];
        loud.iter().sum::<f32>() / loud.len() as f32
    }

    /// A small speaker that distorts, the way through the air, the walls. `echo` is the loudness at the microphone in decibels.
    #[derive(Clone, Copy, Debug)]
    struct Room { delay_ms: usize, decay: f32, echo: f32, noise: f32 }

    impl Room {
        fn echo(&self, voice: &[f32]) -> Vec<f32> {
            let (mut dice, tail) = (Dice(77), (self.decay * RATE as f32) as usize);
            let mut paths = vec![(self.delay_ms * RATE / 1000, 1.0)];
            for _ in 0..60 { let at = ((dice.roll() + 1.0) / 2.0 * tail as f32) as usize; paths.push((self.delay_ms * RATE / 1000 + at, dice.roll() * 0.8 * 10f32.powf(-3.0 * at as f32 / tail as f32))); }
            let (hard, mut out) = (voice.iter().map(|v| (v * 1.5).tanh()).collect::<Vec<_>>(), vec![0.0; voice.len()]);
            for (at, strength) in paths { for (to, v) in out[at..].iter_mut().zip(&hard) { *to += v * strength; } }
            let gain = (power(self.echo) / loudness(&out)).sqrt();
            out.iter_mut().for_each(|v| *v = *v * gain + dice.roll() * 10f32.powf(self.noise / 20.0) * 1.7);
            out
        }
    }

    const MS: usize = FRAME * 1000 / RATE;

    /// Whether somebody seems to speak, for every frame. The sound comes in pieces of so many frames, like from a device.
    fn listen(voice: &[f32], microphone: &[f32], piece: usize) -> Vec<bool> {
        let (mut ear, mut out) = (Ear::new(), Vec::new());
        for (v, m) in voice.chunks_exact(FRAME * piece).zip(microphone.chunks_exact(FRAME * piece)) {
            for f in v.chunks_exact(FRAME) { ear.played(f); }
            for f in m.chunks_exact(FRAME) { ear.heard(&mut f.to_vec()); out.push(ear.speech()); }
        }
        out
    }

    /// The seconds at which speech began.
    fn starts(speech: &[bool]) -> Vec<f32> { speech.windows(2).enumerate().filter(|(_, w)| !w[0] && w[1]).map(|(i, _)| (i * MS) as f32 / 1000.0).collect() }

    /// The computer talks for 16 s, with a pause of so many seconds, and the user speaks into it five times. When the ear was wrong
    /// while the computer was alone, and after how many milliseconds it noticed the user.
    fn conversation(room: Room, pause: f32, user: f32) -> (Vec<f32>, Vec<Option<usize>>) {
        let computer = clip("computer");
        let second = 1.0 + computer.len() as f32 / RATE as f32 + pause;
        let voice = [vec![0.0; RATE], computer.clone(), vec![0.0; (pause * RATE as f32) as usize], computer].concat();
        let mut sound = room.echo(&voice);
        let wrong = starts(&listen(&voice, &sound, 4));
        let words = [(2.0, "yes_delete_them"), (4.5, "yes_delete_them"), (7.0, "open_the_browser"), (second + 1.5, "arabic"), (second + 5.1, "yes_delete_them")].map(|(at, name)| {
            let (words, from) = (clip(name), (at * RATE as f32) as usize);
            let gain = (power(user) / loudness(&words)).sqrt();
            for (i, v) in words.iter().enumerate() { sound[from + i] += v * gain; }
            from / FRAME..(from + words.len()) / FRAME
        });
        let speech = listen(&voice, &sound, 4);
        (wrong, words.into_iter().map(|r| speech[r].iter().position(|s| *s).map(|p| p * MS)).collect())
    }

    #[test]
    fn the_own_voice_is_not_the_user_and_the_user_is_noticed_through_it() {
        std::thread::scope(|threads| for (delay_ms, decay, echo, missed) in [(30, 0.15, -26.0, 0), (60, 0.15, -20.0, 1), (200, 0.15, -26.0, 0)] {
            threads.spawn(move || {
                let room = Room { delay_ms, decay, echo, noise: -58.0 };
                // After the long pause the canceller has to know the room as before.
                let (wrong, noticed) = conversation(room, 4.0, -26.0);
                println!("{room:?}: wrong at {wrong:?}, noticed after {noticed:?}");
                assert!(wrong.is_empty(), "{room:?} {wrong:?}");
                // Zero would be a mistake from before the word.
                assert!(noticed.iter().flatten().all(|ms| (1..1000).contains(ms)) && noticed.iter().filter(|n| n.is_none()).count() <= missed, "{room:?} {noticed:?}");
            });
        });
    }

    #[test]
    fn without_a_voice_every_word_is_noticed_at_once_and_noise_is_not_one() {
        let mut dice = Dice(5);
        let mut noise: Vec<f32> = (0..12 * RATE).map(|_| dice.roll() * 0.01).collect();
        for key in noise.chunks_mut(RATE / 5) { for (i, v) in key[RATE / 10..].iter_mut().take(400).enumerate() { *v += dice.roll() * 0.2 * (-(i as f32) / 60.0).exp(); } }
        let silent = vec![0.0; noise.len()];
        assert!(starts(&listen(&silent, &noise, 1)).is_empty());
        for (at, name) in [(2, "yes_delete_them"), (5, "open_the_browser")] { for (v, word) in noise[at * RATE..].iter_mut().zip(clip(name)) { *v += word * 0.5; } }
        let speech = listen(&silent, &noise, 1);
        let found = starts(&speech);
        assert!(found.len() == 2 && (2.0..2.25).contains(&found[0]) && (5.0..5.25).contains(&found[1]), "{found:?}");
        assert!(!speech[4900 / MS] && !speech[speech.len() - 1]);
    }

    /// In a silence the filters fade to numbers that take a processor many times as long, unless something prevents it.
    #[test]
    fn the_silence_after_the_voice_costs_no_more_than_the_voice() {
        let voice = [clip("computer")[..4 * RATE].to_vec(), vec![0.0; 2 * RATE]].concat();
        let mut best = [std::time::Duration::MAX; 2];
        for _ in 0..3 {
            let mut ear = Ear::new();
            for (n, sound) in voice.chunks_exact(2 * RATE).enumerate() {
                let begun = std::time::Instant::now();
                for frame in sound.chunks_exact(FRAME) { ear.played(frame); ear.heard(&mut frame.iter().map(|v| v * 0.3).collect::<Vec<_>>()); }
                if n > 0 { best[n - 1] = best[n - 1].min(begun.elapsed()); }
            }
        }
        assert!(best[1] < best[0] * 2, "{best:?}");
    }
}
