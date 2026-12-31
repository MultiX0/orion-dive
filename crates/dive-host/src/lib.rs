//! Eyes and hands of the computer that is being controlled.

pub mod files;
pub mod folders;
pub mod keys;
pub mod picture;
pub mod system;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use std::time::Duration;

use anyhow::Result;
use serde::Serialize;

pub use picture::Frame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton { Left, Middle, Right }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

impl Rect {
    pub fn center(&self) -> (i32, i32) { (self.x + self.w / 2, self.y + self.h / 2) }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn area(&self) -> i64 { self.w as i64 * self.h as i64 }
}

/// Something in the front window that can be read or used.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub role: String,
    pub name: String,
    pub value: String,
    pub rect: Rect,
    pub usable: bool,
    pub password: bool,
}

/// Whether the state of a control has this word in it, such as "on" or "disabled". Its text stands in quotes before that and can hold anything.
pub fn says(value: &str, word: &str) -> bool { value.rsplit('"').next().unwrap_or(value).split(", ").any(|w| w == word) }

impl Control {
    pub fn is(&self, word: &str) -> bool { says(&self.value, word) }

    /// The text in it. `value` holds it in quotes, with words about the state behind it.
    pub fn text(&self) -> Option<&str> { let (a, b) = (self.value.find('"')?, self.value.rfind('"')?); (a < b).then(|| &self.value[a + 1..b]) }
}

/// How long reading the controls of a window may take. A slow computer gets more time as long as it has found little.
const SOON: Duration = Duration::from_millis(450);
const LATEST: Duration = Duration::from_millis(1200);
const ENOUGH: usize = 40;

/// The time from the first question until the reading has to end, with so many things found.
fn time_for(found: usize) -> Duration { if found < ENOUGH { LATEST } else { SOON } }

/// What could be read of the front window in the time there was, in reading order. `all` is false when there is more. A program that offers nothing
/// has an empty list with everything in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Controls { pub list: Vec<Control>, pub all: bool }

impl From<Vec<Control>> for Controls { fn from(list: Vec<Control>) -> Self { Self { list, all: true } } }

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Window { pub id: u64, pub title: String, pub app: String, pub front: bool, pub rect: Rect }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Sound { pub percent: u8, pub muted: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media { PlayPause, Next, Previous }

/// Somebody who sits at the controlled computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// The mouse was moved or a key was pressed.
    Hands,
    EscapeTwice,
    /// Nobody is signed in any more, and this machine is of no use from now on.
    Gone,
}

/// What a computer does without its screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Played<'a> { Command(&'a str), Files { what: &'a str, from: &'a [String], to: &'a str }, Facts(&'a [String]) }

/// What is said when Windows keeps us away from a window. It is no order to anybody, so nobody has to look it over.
pub const ADMIN: &str = "Windows lets nobody press or type in this window, because it belongs to a program with administrator rights. Looking at it still works, and a command can read the same facts";

/// One controlled computer. Coordinates are real pixels of its screen.
///
/// Calls may block for a few milliseconds, so run them off the async threads.
pub trait Machine: Send + Sync {
    fn size(&self) -> (u32, u32);
    fn capture(&self) -> Result<Frame>;
    /// Grows whenever something on the screen may have changed. Cheap enough to be read 60 times a second.
    /// Where the system cannot tell, it grows all the time.
    fn changes(&self) -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64 / 8)
    }
    fn pointer(&self) -> Result<(i32, i32)>;
    fn move_to(&self, x: i32, y: i32) -> Result<()>;
    fn button(&self, button: MouseButton, down: bool) -> Result<()>;
    /// Wheel steps. Positive `dy` scrolls down, positive `dx` right.
    fn scroll(&self, dx: i32, dy: i32) -> Result<()>;
    fn key(&self, key: keys::Key, down: bool) -> Result<()>;
    fn type_text(&self, text: &str) -> Result<()>;
    /// Open windows, the uppermost first. One that is minimised has an empty place, because a click never meets it.
    fn windows(&self) -> Result<Vec<Window>>;
    fn focus(&self, id: u64) -> Result<()>;
    fn close(&self, id: u64) -> Result<()>;
    fn controls(&self) -> Result<Controls>;
    /// Opens a program by name, or a file or address with its usual program.
    fn open(&self, target: &str) -> Result<String>;
    fn power(&self, action: Power) -> Result<()>;
    fn sound(&self) -> Result<Sound>;
    fn set_sound(&self, percent: Option<u8>, muted: Option<bool>) -> Result<Sound>;
    /// Acts on whatever is playing now.
    fn media(&self, action: Media) -> Result<()>;
    /// Commands, file steps and facts on a computer that is only played, for tests. A real one says `None`, and they happen on it.
    fn played(&self, _what: Played) -> Option<Result<String>> { None }
    /// The user's own folders.
    fn folders(&self) -> Vec<(&'static str, std::path::PathBuf)> { folders::all() }
    /// A short message in the system's own style, for somebody who sits here.
    fn notify(&self, _title: &str, _text: &str) -> Result<()> { Ok(()) }
    /// Keeps the computer from falling asleep on its own while `on`. The screen may still go dark.
    fn stay_awake(&self, _on: bool) -> Result<()> { Ok(()) }
    /// Shows or removes a thin frame around the screen while the model works.
    fn show_frame(&self, _on: bool) -> Result<()> { Ok(()) }
    /// Calls `f` when somebody at this computer uses the mouse or the keyboard. Input made by this program does not count.
    fn watch_hands(&self, _f: Box<dyn Fn(Touch) + Send + Sync>) -> Result<()> { anyhow::bail!("not possible on this system") }

    fn chord(&self, chord: &[keys::Key]) -> Result<()> {
        for k in chord { self.key(*k, true)?; }
        for k in chord.iter().rev() { self.key(*k, false)?; }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power { Shutdown, Restart, Sleep, Lock }

/// Why a computer cannot be controlled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impossible { NoScreen, NoAccessibility, NoPortal, NotSupported }

impl Impossible {
    pub fn name(self) -> &'static str {
        match self { Impossible::NoScreen => "no_screen", Impossible::NoAccessibility => "no_accessibility", Impossible::NoPortal => "no_portal", Impossible::NotSupported => "not_supported" }
    }
}

impl std::fmt::Display for Impossible {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.name()) }
}

impl std::error::Error for Impossible {}

/// Why a computer shows its screen to no program and takes no input from any, for as long as this lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed { Locked, Asks }

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Closed::Locked => "the computer is locked. Somebody has to unlock it first",
            Closed::Asks => "the system asks a protected question, such as whether a program may make changes. Only somebody at the computer can answer it",
        })
    }
}

impl std::error::Error for Closed {}

/// The computer this program runs on. When it cannot be controlled, the error holds an `Impossible` where the reason is known.
pub fn this_machine() -> Result<Box<dyn Machine>> {
    #[cfg(target_os = "linux")]
    return linux::this_machine();
    #[cfg(windows)]
    return Ok(Box::new(windows::Windows::new()?));
    #[cfg(not(any(target_os = "linux", windows)))]
    anyhow::bail!(Impossible::NotSupported)
}
