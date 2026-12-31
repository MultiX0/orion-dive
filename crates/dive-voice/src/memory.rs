//! Devices in memory that run in real time, for tests and measurements.

use std::{collections::VecDeque, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, thread, time::{Duration, Instant}};

use crate::{Trouble, net::Fault, sound::{Devices, Fill, Lost, Open, Take}};

/// Time from the program to the ear in these devices.
pub const DELAY: Duration = Duration::from_millis(20);

/// How the speaker is heard by the microphone, sample by sample.
pub type Room = Box<dyn FnMut(f32) -> f32 + Send>;

#[derive(Default)]
struct Inside {
    heard: VecDeque<f32>,
    played: Vec<f32>,
    /// What the speaker plays right now, for the microphone.
    air: VecDeque<f32>,
    room: Option<Room>,
    refusal: Option<Trouble>,
    lost: Vec<Lost>,
}

#[derive(Clone)]
pub struct Memory {
    rate: u32,
    inside: Arc<Mutex<Inside>>,
}

struct Running(Arc<AtomicBool>);
impl Drop for Running { fn drop(&mut self) { self.0.store(false, Ordering::Relaxed); } }

impl Memory {
    pub fn new(rate: u32) -> Self { Self { rate, inside: Arc::default() } }

    /// Said into the microphone after everything that waits there already. Silence follows by itself.
    pub fn hear(&self, sound: &[f32]) { self.inside.lock().unwrap().heard.extend(sound); }

    /// What has not been said yet, in samples.
    pub fn waiting(&self) -> usize { self.inside.lock().unwrap().heard.len() }

    /// Everything the speaker has played since it was first opened, silence included.
    pub fn played(&self) -> Vec<f32> { self.inside.lock().unwrap().played.clone() }

    pub fn room(&self, room: Room) { self.inside.lock().unwrap().room = Some(room); }

    /// Takes the devices away, or gives them back with `None`.
    pub fn refuse(&self, why: Option<Trouble>) {
        let mut inside = self.inside.lock().unwrap();
        inside.refusal = why;
        if let Some(why) = why { for mut lost in std::mem::take(&mut inside.lost) { lost(Fault::new(why, "taken away")); } }
    }

    fn open(&self, lost: Lost, mut beat: impl FnMut(&Mutex<Inside>, usize) + Send + 'static) -> Result<Open, Fault> {
        let mut inside = self.inside.lock().unwrap();
        if let Some(why) = inside.refusal { return Err(Fault::new(why, "not there")); }
        inside.lost.push(lost);
        let (on, rate, shared) = (Arc::new(AtomicBool::new(true)), self.rate, self.inside.clone());
        let running = on.clone();
        thread::spawn(move || {
            let begun = Instant::now();
            for n in 1u32.. {
                thread::sleep((begun + Duration::from_millis(10) * n).saturating_duration_since(Instant::now()));
                if !running.load(Ordering::Relaxed) || shared.lock().unwrap().refusal.is_some() { return; }
                beat(&shared, rate as usize / 100);
            }
        });
        Ok(Open { rate: self.rate, keep: Box::new(Running(on)) })
    }
}

impl Devices for Memory {
    fn microphone(&mut self, _: &str, mut take: Take, lost: Lost) -> Result<Open, Fault> {
        let mut seed = 1u32;
        self.open(lost, move |inside, count| {
            let mut inside = inside.lock().unwrap();
            let sound: Vec<f32> = (0..count).map(|_| {
                // A room is never quite silent.
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let echo = inside.air.pop_front().unwrap_or(0.0);
                let echo = inside.room.as_mut().map_or(0.0, |room| room(echo));
                inside.heard.pop_front().unwrap_or(0.0) + echo + (seed >> 16) as f32 / 65536.0 * 0.0004 - 0.0002
            }).collect();
            drop(inside);
            take(&sound);
        })
    }

    fn speaker(&mut self, _: &str, mut fill: Fill, lost: Lost) -> Result<Open, Fault> {
        self.open(lost, move |inside, count| {
            let mut sound = vec![0.0; count];
            fill(&mut sound, DELAY);
            let mut inside = inside.lock().unwrap();
            inside.played.extend(&sound);
            // Without an open microphone nobody listens to the air.
            if inside.air.len() > 50 * count { inside.air.clear(); }
            inside.air.extend(&sound);
        })
    }
}
