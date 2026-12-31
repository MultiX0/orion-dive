//! Eyes and hands on Windows 10 and 11.

mod access;
mod desk;
mod eyes;
mod input;
mod keymap;
mod media;
mod pixels;
mod power;
mod programs;
pub mod sensors;
mod stage;
mod watch;

use std::{sync::{Mutex, MutexGuard, PoisonError}, time::Duration};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, POINT, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint},
        System::{Com::{CoIncrementMTAUsage, CoTaskMemFree}, RemoteDesktop::ProcessIdToSessionId, Threading::GetCurrentProcessId},
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::GetCursorPos,
        },
    },
    core::PWSTR,
};

pub(crate) use programs::known_folder;
use crate::{Closed, Controls, Frame, Machine, Media, MouseButton, Power, Rect, Sound, Touch, Window, keys::Key};

pub struct Windows { desk: desk::Desk, hands: input::Hands, eyes: eyes::Eyes, access: access::Access, stage: stage::Stage, awake: Mutex<Option<power::Awake>> }

impl Windows {
    pub fn new() -> Result<Self> {
        if !has_desktop() { bail!("this program was started where Windows has no desktop, for example as a service. The signed-in user has to start it"); }
        unsafe {
            // Before anything else, so that every coordinate is a real pixel. It fails when the program has already chosen, and then our threads choose for themselves.
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            // From now on every thread may use the objects of the system.
            CoIncrementMTAUsage().context("the object system of Windows does not start")?;
        }
        programs::learn(Duration::ZERO);
        Ok(Self { desk: Default::default(), hands: Default::default(), eyes: Default::default(), access: access::Access::new(), stage: Default::default(), awake: Default::default() })
    }
}

impl Machine for Windows {
    fn size(&self) -> (u32, u32) {
        let _pixels = Pixels::real();
        let s = screen();
        ((s.right - s.left) as u32, (s.bottom - s.top) as u32)
    }

    fn capture(&self) -> Result<Frame> { self.eyes.look() }
    fn changes(&self) -> u64 { self.eyes.changes() }

    fn pointer(&self) -> Result<(i32, i32)> {
        let _pixels = Pixels::real();
        let (mut p, s) = (POINT::default(), screen());
        match unsafe { GetCursorPos(&mut p) } {
            Err(e) if e.code() == E_ACCESSDENIED => bail!(obstacle()),
            done => done.context("the pointer could not be found")?,
        }
        Ok((p.x - s.left, p.y - s.top))
    }

    fn move_to(&self, x: i32, y: i32) -> Result<()> { let _pixels = Pixels::real(); self.hands.move_to(x, y) }
    fn button(&self, button: MouseButton, down: bool) -> Result<()> { let _pixels = Pixels::real(); self.hands.button(button, down) }
    fn scroll(&self, dx: i32, dy: i32) -> Result<()> { let _pixels = Pixels::real(); self.hands.scroll(dx, dy) }
    fn key(&self, key: Key, down: bool) -> Result<()> { self.hands.key(key, down) }
    fn chord(&self, chord: &[Key]) -> Result<()> { self.hands.chord(chord) }
    fn type_text(&self, text: &str) -> Result<()> { self.hands.type_text(text) }

    fn windows(&self) -> Result<Vec<Window>> { let _pixels = Pixels::real(); self.desk.list() }
    fn focus(&self, id: u64) -> Result<()> { desk::focus(id) }
    fn close(&self, id: u64) -> Result<()> { desk::close(id) }
    fn controls(&self) -> Result<Controls> { self.access.front_window() }
    fn open(&self, target: &str) -> Result<String> { programs::open(target) }

    fn power(&self, action: Power) -> Result<()> { power::act(action) }
    fn sound(&self) -> Result<Sound> { media::sound() }
    fn set_sound(&self, percent: Option<u8>, muted: Option<bool>) -> Result<Sound> { media::set_sound(percent, muted) }
    fn media(&self, action: Media) -> Result<()> { media::player(action) }

    fn notify(&self, title: &str, text: &str) -> Result<()> { self.stage.note(title, text) }

    fn stay_awake(&self, on: bool) -> Result<()> {
        let mut awake = lock(&self.awake);
        if !on { *awake = None; } else if awake.is_none() { *awake = Some(power::Awake::new()?); }
        Ok(())
    }

    fn show_frame(&self, on: bool) -> Result<()> { self.stage.frame(on) }
    fn watch_hands(&self, f: Box<dyn Fn(Touch) + Send + Sync>) -> Result<()> { watch::start(f) }
}

/// Asks a program to end, by its number.
pub fn end_process(pid: u32) -> bool { desk::end(pid) }

/// Services and programs started through a remote shell live in the first session, where nobody ever signs in.
fn has_desktop() -> bool {
    let mut session = 0;
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }.is_err() || session != 0
}

/// While this exists, coordinates on this thread are real pixels, whatever the rest of the program has chosen.
struct Pixels(DPI_AWARENESS_CONTEXT);

impl Pixels {
    fn real() -> Self { Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }) }
}

impl Drop for Pixels {
    fn drop(&mut self) { if !self.0.0.is_null() { unsafe { SetThreadDpiAwarenessContext(self.0) }; } }
}

/// The first screen, in the coordinates of the whole desktop.
fn screen() -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let known = unsafe { GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut info) }.as_bool();
    let r = info.rcMonitor;
    if known && r.right > r.left && r.bottom > r.top { r } else { RECT { left: 0, top: 0, right: 1280, bottom: 720 } }
}

/// From the coordinates of the desktop to those of the first screen.
fn relative(r: RECT) -> Rect {
    let s = screen();
    Rect { x: r.left - s.left, y: r.top - s.top, w: r.right - r.left, h: r.bottom - r.top }
}

/// Why Windows refuses input and pictures at the moment.
fn obstacle() -> Closed { if power::is_locked() { Closed::Locked } else { Closed::Asks } }

/// A panic elsewhere does not make our data unusable.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(PoisonError::into_inner) }

/// Text up to the first zero.
fn wide(text: &[u16]) -> String { String::from_utf16_lossy(&text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())]) }

/// Takes over a text that Windows has allocated for us.
fn taken(text: PWSTR) -> String {
    if text.is_null() { return String::new(); }
    let s = String::from_utf16_lossy(unsafe { text.as_wide() });
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    s
}
