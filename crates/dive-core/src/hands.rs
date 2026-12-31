//! The hands of the person at the controller, carried out in order on their own thread.

use std::{sync::{Arc, Mutex, atomic::{AtomicU64, Ordering::Relaxed}, mpsc}, time::{Duration, Instant}};

use dive_host::{Machine, MouseButton, keys};
use dive_proto::{Button, Input};

/// Positions travel on a faster way than clicks. For this long after a click, late ones do not count.
const LATE: Duration = Duration::from_millis(80);

/// A long text is typed in pieces of so many characters, because one that has begun cannot be taken back.
const PIECE: usize = 500;

type Task = Box<dyn FnOnce(&dyn Machine) + Send>;

enum Do { Move, Input(u64, Input), Release, Then(Task) }

pub struct Hands {
    to: mpsc::Sender<Do>,
    place: Arc<Mutex<Option<(f32, f32)>>>,
    /// Which device the input is from. What an earlier one has left behind is not carried out.
    turn: Arc<AtomicU64>,
}

impl Hands {
    pub fn start(machine: Arc<dyn Machine>) -> Self {
        let (to, jobs) = mpsc::channel();
        let (place, turn) = (Arc::new(Mutex::new(None)), Arc::new(AtomicU64::new(0)));
        let (newest, now) = (place.clone(), turn.clone());
        std::thread::spawn(move || work(machine.as_ref(), jobs, &newest, &now));
        Self { to, place, turn }
    }

    pub fn input(&self, input: Input) { let _ = self.to.send(Do::Input(self.turn.load(Relaxed), input)); }

    /// The device has lost its rights. Its input can have come much faster than it is carried out.
    pub fn forget(&self) { self.turn.fetch_add(1, Relaxed); }

    /// Only the newest position is carried out, however many arrive meanwhile.
    pub fn move_to(&self, x: f32, y: f32) { if self.place.lock().unwrap().replace((x, y)).is_none() { let _ = self.to.send(Do::Move); } }

    /// Lets go of every button, so that nothing stays pressed when the connection ends.
    pub fn release(&self) { let _ = self.to.send(Do::Release); }

    /// Something else that belongs into the same order.
    pub fn then(&self, f: Task) { let _ = self.to.send(Do::Then(f)); }
}

fn work(m: &dyn Machine, jobs: mpsc::Receiver<Do>, newest: &Mutex<Option<(f32, f32)>>, now: &AtomicU64) {
    let mut held: Vec<MouseButton> = Vec::new();
    let mut clicked: Option<Instant> = None;
    let go = |x: f32, y: f32| {
        let (w, h) = m.size();
        let pixel = |part: f32, size: u32| ((part.clamp(0.0, 1.0) * size as f32) as i32).min(size as i32 - 1);
        m.move_to(pixel(x, w), pixel(y, h))
    };
    for job in jobs {
        // One failed input must not stop the ones after it.
        let _ = match job {
            Do::Move => {
                let place = newest.lock().unwrap().take();
                match place { Some((x, y)) if held.is_empty() && clicked.is_none_or(|t| t.elapsed() > LATE) => go(x, y), _ => Ok(()) }
            }
            Do::Input(turn, _) if turn != now.load(Relaxed) => Ok(()),
            Do::Input(_, Input::Move { x, y }) => go(x, y),
            Do::Input(_, Input::Down { x, y, button }) => { held.push(real(button)); go(x, y).and_then(|()| m.button(real(button), true)) }
            Do::Input(_, Input::Up { x, y, button }) => {
                held.retain(|b| *b != real(button));
                clicked = Some(Instant::now());
                let moved = go(x, y);
                m.button(real(button), false).and(moved)
            }
            Do::Input(_, Input::Scroll { x, y, dx, dy }) => go(x, y).and_then(|()| m.scroll(dx.clamp(-50, 50), dy.clamp(-50, 50))),
            Do::Input(turn, Input::Text { text }) => {
                let text: Vec<char> = text.chars().collect();
                text.chunks(PIECE).take_while(|_| turn == now.load(Relaxed)).try_for_each(|piece| m.type_text(&piece.iter().collect::<String>()))
            }
            Do::Input(_, Input::Key { key }) => keys::parse(&key).and_then(|chord| m.chord(&chord)),
            Do::Release => { for b in held.drain(..) { let _ = m.button(b, false); } Ok(()) }
            Do::Then(f) => { f(m); Ok(()) }
        };
    }
}

fn real(b: Button) -> MouseButton { match b { Button::Left => MouseButton::Left, Button::Middle => MouseButton::Middle, Button::Right => MouseButton::Right } }
