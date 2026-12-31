//! A Wayland desktop that lets helpers see and act through the protocols of wlroots: Raspberry Pi OS with labwc, sway, Hyprland and others.

mod hands;
mod keyboard;
mod outline;
mod place;
mod pointer;
mod portrait;
mod screen;
mod stage;
mod windows;
mod wire;

use std::{process::{Command, Stdio}, sync::{Arc, Mutex}, time::{Duration, Instant}};

use anyhow::{Context, Result, bail};

use self::{keyboard::Keyboard, pointer::Mouse, stage::Seen, wire::{Listener, Wire}};
use super::{access::Access, devices, lock, media, programs, session::Session};
use crate::{Closed, Controls, Frame, Machine, Media, MouseButton, Power, Rect, Sound, Touch, Window, keys::Key};

pub struct Wayland {
    wire: Arc<Wire>,
    mouse: Mouse,
    keyboard: Keyboard,
    access: Option<Access>,
    place: place::Memory,
    session: Session,
    /// When the screen was dark and somebody had to be woken last.
    woken: Mutex<Option<Instant>>,
}

/// Programs that lock such a desktop, and how each of them is asked to do it in the background.
const LOCKERS: [(&str, &[&str]); 4] = [("swaylock", &["-f"]), ("gtklock", &["-d"]), ("waylock", &["-fork-on-lock"]), ("hyprlock", &[])];

impl Wayland {
    pub fn new() -> Result<Self> {
        let wire = Arc::new(Wire::new()?);
        // Both stay plugged in for as long as this program runs. A desktop without any keyboard hides it from its programs, and the first letters
        // would be gone before they have noticed a new one.
        let (mouse, keyboard) = (Mouse::new(wire.clone())?, Keyboard::new(wire.clone())?);
        let access = Access::new().inspect_err(|e| eprintln!("controls of programs cannot be read: {e}")).ok();
        Ok(Self { wire, mouse, keyboard, access, place: Default::default(), session: Session::new(), woken: Mutex::new(None) })
    }

    fn locked(&self) -> bool { self.session.locked() || stage::look(&self.wire) == Seen::Locked }

    /// Behind a dark screen there can be a lock as well, so it is lit before anything is done.
    fn unlocked(&self) -> Result<()> {
        if self.session.locked() { bail!(Closed::Locked) }
        let seen = match stage::look(&self.wire) { Seen::Dark if self.wake() => stage::look(&self.wire), s => s };
        if seen == Seen::Locked { bail!(Closed::Locked) }
        Ok(())
    }

    /// A desktop that has switched its screen off for want of input switches it on again when the mouse is touched. Tells whether that has helped.
    fn wake(&self) -> bool {
        const AGAIN: Duration = Duration::from_secs(10);
        let mut woken = lock(&self.woken);
        if woken.is_some_and(|t| t.elapsed() < AGAIN) { return false; }
        *woken = Some(Instant::now());
        if self.wire.act(|| self.mouse.nudge()).is_err() { return false; }
        (0..8).any(|_| { std::thread::sleep(screen::REST); screen::capture(&self.wire).is_ok() })
    }

    /// The system only passes the word on, and on a plain desktop nobody listens to it.
    fn lock_screen(&self) -> Result<()> {
        let told = super::power(Power::Lock);
        let soon = |n: u32| (0..n).any(|_| { std::thread::sleep(Duration::from_millis(100)); self.locked() });
        if told.is_ok() && soon(8) { return Ok(()); }
        for (program, args) in LOCKERS {
            let Ok(mut child) = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { continue };
            // Some stay, others leave a child of their own behind.
            std::thread::spawn(move || child.wait());
            if soon(30) { return Ok(()); }
        }
        bail!("this desktop has no program that locks the screen")
    }
}

impl Machine for Wayland {
    fn size(&self) -> (u32, u32) { self.wire.state().screen().map_or((1280, 720), |o| { let (w, h) = o.size(); (w as u32, h as u32) }) }

    fn capture(&self) -> Result<Frame> { self.unlocked()?; screen::capture(&self.wire) }

    fn changes(&self) -> u64 { screen::changes(&self.wire) }

    fn pointer(&self) -> Result<(i32, i32)> { self.mouse.at() }

    fn move_to(&self, x: i32, y: i32) -> Result<()> { self.unlocked()?; self.wire.act(|| self.mouse.move_to(x, y)) }
    fn button(&self, button: MouseButton, down: bool) -> Result<()> { self.unlocked()?; self.wire.act(|| self.mouse.button(button, down)) }
    fn scroll(&self, dx: i32, dy: i32) -> Result<()> { self.unlocked()?; self.wire.act(|| self.mouse.scroll(dx, dy)) }
    fn key(&self, key: Key, down: bool) -> Result<()> { self.unlocked()?; self.wire.act(|| self.keyboard.key(key, down)) }
    fn type_text(&self, text: &str) -> Result<()> { self.unlocked()?; self.wire.act(|| self.keyboard.type_text(text)) }

    fn windows(&self) -> Result<Vec<Window>> {
        self.wire.tools.tops.as_ref().context("this desktop does not tell which windows are open")?;
        Ok(self.wire.state().tops.list())
    }

    fn focus(&self, id: u64) -> Result<()> { windows::focus(&self.wire, id) }
    fn close(&self, id: u64) -> Result<()> { windows::close(&self.wire, id) }

    fn controls(&self) -> Result<Controls> {
        let Some(access) = &self.access else { return Ok(Vec::new().into()) };
        self.unlocked()?;
        let (w, h) = self.size();
        Ok(access.front_window(|name, own| place::fit(&self.wire, &self.place, name, own), Rect { x: 0, y: 0, w: w as i32, h: h as i32 }))
    }

    fn open(&self, target: &str) -> Result<String> { programs::open(target) }
    fn power(&self, action: Power) -> Result<()> { if let Power::Lock = action { self.lock_screen() } else { super::power(action) } }
    fn sound(&self) -> Result<Sound> { media::sound() }
    fn set_sound(&self, percent: Option<u8>, muted: Option<bool>) -> Result<Sound> { media::set_sound(percent, muted) }
    fn media(&self, action: Media) -> Result<()> { media::player(action) }
    fn notify(&self, title: &str, text: &str) -> Result<()> { self.session.note(title, text) }
    fn stay_awake(&self, on: bool) -> Result<()> { self.session.stay_awake(on) }

    fn show_frame(&self, on: bool) -> Result<()> { stage::frame(&self.wire, on) }

    fn watch_hands(&self, f: Box<dyn Fn(Touch) + Send + Sync>) -> Result<()> {
        let f: Listener = Arc::from(f);
        let (all, wire) = (f.clone(), Arc::downgrade(&self.wire));
        // The devices tell more than the desktop does: how far the mouse went, and that Escape was pressed twice.
        match devices::start(move |t| all(t), move || wire.upgrade().is_some_and(|w| !w.state().gone)) {
            Ok(()) => { self.wire.listen(hands::only_the_end(f)); Ok(()) }
            Err(_) => hands::start(&self.wire, f),
        }
    }
}

#[cfg(test)]
mod tests;
