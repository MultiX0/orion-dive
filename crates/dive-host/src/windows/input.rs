//! Mouse and keyboard through SendInput.

use std::{
    sync::{Arc, Condvar, Mutex, OnceLock, PoisonError, atomic::{AtomicBool, Ordering}},
    thread::sleep, time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use windows::Win32::{
    Foundation::{E_ACCESSDENIED, POINT},
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, GetKeyboardLayout, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
            MAPVK_VK_TO_VSC_EX, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
            MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyExW, SendInput, VIRTUAL_KEY, VkKeyScanExW,
        },
        WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, GetWindowThreadProcessId, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetCursorPos},
    },
};

use super::{desk, keymap::{self, Reserved, Stroke}, lock, obstacle, power, screen};
use crate::{MouseButton, keys::Key};

/// Marks our own input, so that the watch for somebody's hands can tell it apart. Raw input hands on 32 bits of it.
pub const OWN: usize = 0x4f72_6469;

// Keyboards repeat a held key by themselves, input from programs does not.
const DELAY: Duration = Duration::from_millis(500);
const PACE: Duration = Duration::from_millis(33);
/// Longer than anybody wants a key to be held. A broken connection must not repeat it for ever.
const LONGEST: Duration = Duration::from_secs(60);

/// The picture asks more often whether the computer is locked, so that a movement of the mouse seldom has to wait for the answer.
const LATELY: Duration = Duration::from_secs(3);

const NOTCH: i32 = 120;

/// A key number that Windows leaves free. Pressed in between, it keeps Alt and Super from opening something when they go up.
const NOTHING: Press = Press::Key(Stroke { vk: 0xe8, scan: 0, extended: false });

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press { Key(Stroke), Unit(u16) }

impl Press {
    fn input(self, down: bool) -> INPUT {
        let mut flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
        let (vk, scan) = match self {
            Press::Key(s) => { if s.extended { flags |= KEYEVENTF_EXTENDEDKEY; } (s.vk, s.scan) }
            Press::Unit(u) => { flags |= KEYEVENTF_UNICODE; (0, u) }
        };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OWN } } }
    }
}

struct Held { key: Key, presses: Vec<Press>, next: Option<Instant>, until: Instant }

#[derive(Default)]
struct State { held: Mutex<Vec<Held>>, buttons: Mutex<Vec<MouseButton>>, news: Condvar, end: AtomicBool }

#[derive(Default)]
pub struct Hands { state: Arc<State>, repeats: OnceLock<()> }

impl Hands {
    pub fn move_to(&self, x: i32, y: i32) -> Result<()> {
        power::unlocked(LATELY)?;
        let s = screen();
        let (x, y) = (x.clamp(0, s.right - s.left - 1) + s.left, y.clamp(0, s.bottom - s.top - 1) + s.top);
        let metric = |n| unsafe { GetSystemMetrics(n) };
        let dx = absolute(x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN));
        let dy = absolute(y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN));
        send(&[mouse(dx, dy, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)])?;
        let there = || { let mut p = POINT::default(); unsafe { GetCursorPos(&mut p) }.is_ok() && (p.x, p.y) == (x, y) };
        if there() { return Ok(()); }
        // Windows drops our input without a word while a program with more rights lies under the pointer.
        let _ = unsafe { SetCursorPos(x, y) };
        if !there() && [desk::front(), desk::under(x, y)].into_iter().flatten().any(desk::above_us) { bail!(desk::ADMIN); }
        Ok(())
    }

    pub fn button(&self, button: MouseButton, down: bool) -> Result<()> {
        if down { reaches_pointer()?; }
        // Windows swaps the buttons of left-handed people after us, and "left" here means the main one.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let real = match button { MouseButton::Left if swapped => MouseButton::Right, MouseButton::Right if swapped => MouseButton::Left, b => b };
        send(&[mouse(0, 0, 0, match (real, down) {
            (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN, (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
            (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN, (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
            (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN, (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
        })])?;
        let mut held = lock(&self.state.buttons);
        held.retain(|b| *b != button);
        if down { held.push(button); }
        Ok(())
    }

    pub fn scroll(&self, dx: i32, dy: i32) -> Result<()> {
        reaches_pointer()?;
        // The wheel counts away from the user as positive, the sideways wheel to the right.
        let notches = |n: i32, unit: i32, flag| (0..n.unsigned_abs().min(60)).map(move |_| mouse(0, 0, unit * n.signum(), flag));
        let all: Vec<INPUT> = notches(dy, -NOTCH, MOUSEEVENTF_WHEEL).chain(notches(dx, NOTCH, MOUSEEVENTF_HWHEEL)).collect();
        if all.is_empty() { Ok(()) } else { send(&all) }
    }

    pub fn key(&self, key: Key, down: bool) -> Result<()> {
        let mut held = lock(&self.state.held);
        let presses = presses(key);
        let Some(last) = presses.last().copied() else { bail!("this key does not exist here") };
        // With Shift let go first, the same key comes back under another name.
        let known = held.iter().position(|h| h.key == key || h.presses.last() == Some(&last));
        if !down { return send(&ups(&known.map_or(presses, |i| held.remove(i).presses))); }
        if let Some(i) = known { held[i].next = None; return send(&[last.input(true)]); }
        let chord: Vec<Key> = held.iter().map(|h| h.key).chain([key]).collect();
        if is_done_otherwise(&mut held, &chord)? { return Ok(()); }
        reaches_front()?;
        send(&downs(&presses)).inspect_err(|_| { let _ = send(&ups(&presses)); })?;
        for h in held.iter_mut() { h.next = None; }
        let now = Instant::now();
        held.push(Held { key, presses, next: (!keymap::is_modifier(key)).then(|| now + DELAY), until: now + LONGEST });
        drop(held);
        self.state.news.notify_all();
        self.repeats.get_or_init(|| {
            let state = self.state.clone();
            let _ = std::thread::Builder::new().name("key repeat".into()).spawn(move || repeat(&state));
        });
        Ok(())
    }

    /// All keys of a chord go out together, so nothing can come between them and nothing stays down.
    pub fn chord(&self, chord: &[Key]) -> Result<()> {
        if is_done_otherwise(&mut lock(&self.state.held), chord)? { return Ok(()); }
        reaches_front()?;
        let presses = match keymap::written(chord) { Some(c) => writing(c), None => chord.iter().flat_map(|k| presses(*k)).collect() };
        if presses.is_empty() { bail!("this key does not exist here"); }
        send(&[downs(&presses), ups(&presses)].concat()).inspect_err(|_| { let _ = send(&ups(&presses)); })
    }

    pub fn type_text(&self, text: &str) -> Result<()> {
        reaches_front()?;
        self.let_go_of_modifiers()?;
        let (front, mut done) = (reader(), 0);
        for part in parts(text) {
            if done > 0 {
                // Programs take in long texts better in portions.
                sleep(Duration::from_millis(5));
                if reader() != front { bail!("another program came to the front after about {done} characters, so the rest was not typed"); }
            }
            let inputs: Vec<INPUT> = part.iter().flat_map(|p| [p.input(true), p.input(false)]).collect();
            send(&inputs).inspect_err(|_| { let _ = send(&part.iter().map(|p| p.input(false)).collect::<Vec<_>>()); })?;
            done += part.len();
        }
        Ok(())
    }

    /// Text would turn into shortcuts while a modifier is down.
    fn let_go_of_modifiers(&self) -> Result<()> {
        lock(&self.state.held).retain(|h| !keymap::is_modifier(h.key));
        let right = [(0xa1, 0x36, false), (0xa3, 0x1d, true), (0x5c, 0x5c, true)].map(|(vk, scan, extended)| Stroke { vk, scan, extended });
        let left = [Key::Shift, Key::Ctrl, Key::Alt, Key::AltGr, Key::Super].into_iter().filter_map(keymap::fixed);
        let down: Vec<INPUT> = left.chain(right).filter(|s| unsafe { GetAsyncKeyState(s.vk as i32) } < 0).map(|s| Press::Key(s).input(false)).collect();
        if down.is_empty() { Ok(()) } else { send(&[vec![NOTHING.input(true), NOTHING.input(false)], down].concat()) }
    }
}

impl Drop for Hands {
    fn drop(&mut self) {
        self.state.end.store(true, Ordering::Relaxed);
        let keys: Vec<Held> = lock(&self.state.held).drain(..).collect();
        for h in keys.iter().rev() { let _ = send(&ups(&h.presses)); }
        let buttons = lock(&self.state.buttons).clone();
        for b in buttons { let _ = self.button(b, false); }
        self.state.news.notify_all();
    }
}

fn repeat(state: &State) {
    let mut held = lock(&state.held);
    while !state.end.load(Ordering::Relaxed) {
        let now = Instant::now();
        for h in held.iter_mut() {
            let Some(next) = h.next.filter(|n| *n <= now) else { continue };
            h.next = (now < h.until).then_some((next + PACE).max(now));
            if let (Some(last), Some(_)) = (h.presses.last(), h.next) { let _ = send(&[last.input(true)]); }
        }
        held = match held.iter().filter_map(|h| h.next).min() {
            Some(next) => state.news.wait_timeout(held, next.saturating_duration_since(now)).unwrap_or_else(PoisonError::into_inner).0,
            None => state.news.wait(held).unwrap_or_else(PoisonError::into_inner),
        };
    }
}

/// Windows counts absolute positions in 65536 steps over all screens together. The step in the middle of a pixel hits it.
fn absolute(at: i32, start: i32, length: i32) -> i32 {
    let n = length.max(1) as i64;
    let at = (at as i64 - start as i64).clamp(0, n - 1);
    ((2 * at + 1) * 65536 / (2 * n)) as i32
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: OWN } } }
}

fn send(inputs: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } as usize;
    if sent == inputs.len() { return Ok(()); }
    let error = windows::core::Error::from_thread();
    if error.code() == E_ACCESSDENIED { bail!(obstacle()); }
    Err(error).context("Windows did not accept the input")
}

/// Makes this program the one with the last input, which lets it bring windows to the front.
pub fn touch() { let _ = send(&[mouse(0, 0, 0, MOUSE_EVENT_FLAGS(0))]); }

/// Wakes a dark screen: one pixel there and back.
pub fn nudge() { let _ = send(&[mouse(1, 0, 0, MOUSEEVENTF_MOVE), mouse(-1, 0, 0, MOUSEEVENTF_MOVE)]); }

/// Alt also counts as a user who wants another window.
pub fn with_alt(then: impl FnOnce()) {
    let alt = Press::Key(Stroke { vk: 0xa4, scan: 0x38, extended: false });
    let _ = send(&[alt.input(true), NOTHING.input(true), NOTHING.input(false)]);
    then();
    let _ = send(&[alt.input(false)]);
}

fn reaches_front() -> Result<()> {
    power::unlocked(LATELY)?;
    if desk::front().is_some_and(desk::above_us) { bail!(desk::ADMIN); }
    Ok(())
}

fn reaches_pointer() -> Result<()> {
    power::unlocked(LATELY)?;
    let mut p = POINT::default();
    if unsafe { GetCursorPos(&mut p) }.is_ok() && desk::under(p.x, p.y).is_some_and(desk::above_us) { bail!(desk::ADMIN); }
    Ok(())
}

/// The program that gets the keys. The start menu hands over to the search as soon as somebody types, and both count as one.
fn reader() -> Option<u32> { desk::front().map(|w| if desk::class(w) == "Windows.UI.Core.CoreWindow" { 0 } else { desk::process(w) }) }

/// Windows ignores a few chords from programs. One of them it offers as a call.
fn is_done_otherwise(held: &mut Vec<Held>, down: &[Key]) -> Result<bool> {
    match keymap::reserved(down) {
        Some(Reserved::Lock) => {
            // Once the lock screen is there, nobody can let go of these keys any more.
            let keys: Vec<INPUT> = held.drain(..).rev().flat_map(|h| ups(&h.presses)).collect();
            if !keys.is_empty() { send(&[vec![NOTHING.input(true), NOTHING.input(false)], keys].concat())?; }
            power::lock_screen().map(|_| true)
        }
        Some(Reserved::Attention) => bail!("Windows does not let programs press Ctrl+Alt+Delete"),
        None => Ok(false),
    }
}

fn downs(presses: &[Press]) -> Vec<INPUT> { presses.iter().map(|p| p.input(true)).collect() }
fn ups(presses: &[Press]) -> Vec<INPUT> { presses.iter().rev().map(|p| p.input(false)).collect() }

/// The layout of the program that will get the keys.
fn layout() -> HKL {
    let thread = desk::front().map_or(0, |w| unsafe { GetWindowThreadProcessId(w, None) });
    let layout = unsafe { GetKeyboardLayout(thread) };
    if layout.is_invalid() { unsafe { GetKeyboardLayout(0) } } else { layout }
}

fn on_layout(vk: u16, layout: HKL) -> Press {
    let code = unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC_EX, Some(layout)) };
    Press::Key(Stroke { vk, scan: (code & 0xff) as u16, extended: code >> 8 & 0xe0 == 0xe0 })
}

/// The key that writes a character on this layout, and which modifiers it needs: 1 is Shift, 6 is AltGr.
fn find(c: char, layout: HKL) -> Option<(u16, u8)> {
    if c.len_utf16() > 1 { return None; }
    let found = unsafe { VkKeyScanExW(c as u32 as u16, layout) };
    (found != -1).then_some(((found & 0xff) as u16, (found >> 8) as u8))
}

fn shifted(vk: u16, shift: bool, layout: HKL) -> Vec<Press> {
    keymap::fixed(Key::Shift).filter(|_| shift).map(Press::Key).into_iter().chain([on_layout(vk, layout)]).collect()
}

fn units(c: char) -> Vec<Press> { c.encode_utf16(&mut [0; 2]).iter().map(|u| Press::Unit(*u)).collect() }

/// The keys behind a name. In a chord Shift is pressed on its own, so letters use their plain key.
fn presses(key: Key) -> Vec<Press> {
    let Key::Char(c) = key else { return keymap::fixed(key).map(Press::Key).into_iter().collect() };
    let layout = layout();
    if let Some(vk) = keymap::plain(c) { return vec![on_layout(vk, layout)]; }
    match find(c, layout) {
        Some((vk, needs @ 0..=1)) => shifted(vk, needs == 1, layout),
        Some(_) => units(c),
        None => keymap::american(c).map_or_else(|| units(c), |(vk, shift)| shifted(vk, shift, layout)),
    }
}

/// A character on its own shall appear as it is, with a real key where the layout has one.
fn writing(c: char) -> Vec<Press> {
    let layout = layout();
    match find(c, layout) { Some((vk, needs @ 0..=1)) => shifted(vk, needs == 1, layout), _ => units(c) }
}

/// Text as key presses in portions. A character of two units is never torn apart.
fn parts(text: &str) -> Vec<Vec<Press>> {
    const PORTION: usize = 32;
    let mut parts: Vec<Vec<Press>> = Vec::new();
    for c in text.chars() {
        let next = match c {
            '\n' => vec![Press::Key(Stroke { vk: 0x0d, scan: 0x1c, extended: false })],
            '\t' => vec![Press::Key(Stroke { vk: 0x09, scan: 0x0f, extended: false })],
            c if c.is_control() => continue,
            c => units(c),
        };
        match parts.last_mut() { Some(p) if p.len() + next.len() <= PORTION => p.extend(next), _ => parts.push(next) }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_hit_the_exact_pixel() {
        // One screen, two side by side, one to the left of the first, very large ones.
        for (start, n) in [(0, 1366), (0, 1920), (-1920, 3840), (-2560, 6400), (0, 7680), (0, 15360), (0, 1)] {
            for at in start..start + n {
                let v = absolute(at, start, n) as i64;
                assert!((0..65536).contains(&v));
                // Windows may divide by either number.
                for steps in [65535, 65536] { assert_eq!(v * n as i64 / steps, (at - start) as i64, "{at} of {n}"); }
            }
        }
        assert_eq!(absolute(-5, 0, 100), absolute(0, 0, 100));
        assert_eq!(absolute(500, 0, 100), absolute(99, 0, 100));
    }

    #[test]
    fn text_becomes_units_and_real_keys() {
        let enter = Press::Key(Stroke { vk: 0x0d, scan: 0x1c, extended: false });
        let tab = Press::Key(Stroke { vk: 0x09, scan: 0x0f, extended: false });
        assert_eq!(parts("a\r\nب\t\u{7}"), [vec![Press::Unit(0x61), enter, Press::Unit(0x628), tab]]);
        assert_eq!(parts("🚀"), [vec![Press::Unit(0xd83d), Press::Unit(0xde80)]]);
        assert!(parts("").is_empty() && parts("\r").is_empty());
    }

    #[test]
    fn long_texts_are_portioned_without_tearing_pairs() {
        let text = format!("x{}", "🚀".repeat(100));
        let all = parts(&text);
        assert!(all.len() > 5 && all.iter().all(|p| p.len() <= 32));
        for p in &all { assert!(!matches!(p.last(), Some(Press::Unit(0xd800..0xdc00))) && !matches!(p[0], Press::Unit(0xdc00..0xe000))); }
        let units: Vec<u16> = all.concat().iter().map(|p| match p { Press::Unit(u) => *u, Press::Key(_) => 0 }).collect();
        assert_eq!(String::from_utf16(&units).unwrap(), text);
    }

    #[test]
    fn input_carries_our_mark() {
        let key = Press::Key(Stroke { vk: 0x27, scan: 0x4d, extended: true });
        let (down, up) = unsafe { (key.input(true).Anonymous.ki, key.input(false).Anonymous.ki) };
        assert_eq!((down.wVk.0, down.wScan, down.dwFlags, down.dwExtraInfo), (0x27, 0x4d, KEYEVENTF_EXTENDEDKEY, OWN));
        assert_eq!(up.dwFlags, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
        let unit = unsafe { Press::Unit(0x628).input(true).Anonymous.ki };
        assert_eq!((unit.wVk.0, unit.wScan, unit.dwFlags), (0, 0x628, KEYEVENTF_UNICODE));
        assert_eq!(unsafe { mouse(0, 0, -NOTCH, MOUSEEVENTF_WHEEL).Anonymous.mi.mouseData } as i32, -120);
        assert_eq!(OWN as u32 as usize, OWN);
    }
}
