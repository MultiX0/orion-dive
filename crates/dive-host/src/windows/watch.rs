//! Notices when somebody at the computer moves the mouse, touches the screen or presses a key.
//! Raw input comes beside the ordinary input, so nothing on this computer waits for us.

use std::{sync::{Arc, Mutex, mpsc}, thread::sleep, time::{Duration, Instant}};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Foundation::HWND,
        UI::{
            Input::{
                GetRawInputBuffer, MOUSE_MOVE_ABSOLUTE, RAWINPUTDEVICE, RAWINPUTHEADER, RAWKEYBOARD, RAWMOUSE, RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE, RegisterRawInputDevices,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DispatchMessageW, GetQueueStatus, HWND_MESSAGE, MSG, MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_POSTMESSAGE,
                QS_RAWINPUT, QS_SENDMESSAGE, RI_KEY_BREAK, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT,
            },
        },
    },
    core::w,
};

use super::{input::OWN, lock};
use crate::Touch;

type Listener = Arc<dyn Fn(Touch) + Send + Sync>;

// Windows hands raw input to one window per program, so all listeners share it.
static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());
static RUNNING: Mutex<bool> = Mutex::new(false);

const ESCAPE: u16 = 0x1b;
const TWICE: Duration = Duration::from_millis(600);

pub fn start(f: Box<dyn Fn(Touch) + Send + Sync>) -> Result<()> {
    let mut running = lock(&RUNNING);
    if !*running {
        let (tell, ready) = mpsc::channel();
        std::thread::Builder::new().name("hands".into()).spawn(move || match listen() {
            Ok(window) => { let _ = tell.send(Ok(())); run(window); }
            Err(e) => { let _ = tell.send(Err(e)); }
        })?;
        ready.recv().context("the watch ended early")??;
        *running = true;
    }
    lock(&LISTENERS).push(Arc::from(f));
    Ok(())
}

/// Mouse, keyboard, touch screen and pen, as the numbers of the USB standard.
const DEVICES: [(u16, u16); 4] = [(1, 2), (1, 6), (0x0d, 4), (0x0d, 2)];

fn listen() -> Result<HWND> {
    unsafe {
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).context("no window for the input could be made")?;
        let devices = DEVICES.map(|(page, usage)| RAWINPUTDEVICE { usUsagePage: page, usUsage: usage, dwFlags: RIDEV_INPUTSINK, hwndTarget: window });
        let size = size_of::<RAWINPUTDEVICE>() as u32;
        RegisterRawInputDevices(&devices, size).or_else(|_| RegisterRawInputDevices(&devices[..2], size)).context("Windows does not let this program watch mouse and keyboard")?;
        Ok(window)
    }
}

fn run(window: HWND) {
    let mut judge = Judge::default();
    let mut buffer = vec![0u64; 4096];
    let mut told: Option<Instant> = None;
    loop {
        let any = QS_RAWINPUT | QS_SENDMESSAGE | QS_POSTMESSAGE;
        unsafe {
            MsgWaitForMultipleObjectsEx(None, u32::MAX, any, MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS(0));
            // The next wait shall end only for something new.
            GetQueueStatus(any);
        }
        read(&mut buffer, |event| {
            let now = Instant::now();
            let Some(touch) = judge.see(event, now) else { return };
            // Whoever listens needs to know that, not how often.
            if touch == Touch::Hands && told.is_some_and(|t| now - t < Duration::from_millis(100)) { return; }
            told = Some(now);
            let listeners = lock(&LISTENERS).clone();
            for f in listeners { f(touch); }
        });
        let mut m = MSG::default();
        for (first, last) in [(0, WM_INPUT - 1), (WM_INPUT + 1, u32::MAX)] {
            while unsafe { PeekMessageW(&mut m, Some(window), first, last, PM_REMOVE) }.as_bool() { unsafe { DispatchMessageW(&m) }; }
        }
        // Fast mice report thousands of times a second. In portions they cost next to nothing.
        sleep(Duration::from_millis(15));
    }
}

/// Takes everything that has gathered. Marked input is our own.
fn read(buffer: &mut [u64], mut each: impl FnMut(Event)) {
    let head = size_of::<RAWINPUTHEADER>();
    loop {
        let mut size = size_of_val(buffer) as u32;
        let n = unsafe { GetRawInputBuffer(Some(buffer.as_mut_ptr().cast()), &mut size, head as u32) };
        if n == 0 || n == u32::MAX { return; }
        let (bytes, mut at) = (buffer.as_ptr().cast::<u8>(), 0);
        for _ in 0..n {
            if at + head > size_of_val(buffer) { break; }
            let header = unsafe { bytes.add(at).cast::<RAWINPUTHEADER>().read() };
            let data = at + head;
            let fits = |size: usize| data + size <= size_of_val(buffer);
            if header.dwType == RIM_TYPEMOUSE.0 && fits(size_of::<RAWMOUSE>()) {
                let m = unsafe { bytes.add(data).cast::<RAWMOUSE>().read() };
                if m.ulExtraInformation as usize != OWN {
                    if unsafe { m.Anonymous.Anonymous }.usButtonFlags != 0 { each(Event::Button); }
                    each(Event::Move { x: m.lLastX, y: m.lLastY, absolute: m.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 != 0 });
                }
            } else if header.dwType == RIM_TYPEKEYBOARD.0 && fits(size_of::<RAWKEYBOARD>()) {
                let k = unsafe { bytes.add(data).cast::<RAWKEYBOARD>().read() };
                if k.ExtraInformation as usize != OWN { each(Event::Key { vk: k.VKey, down: k.Flags as u32 & RI_KEY_BREAK == 0 }); }
            } else {
                each(Event::Finger);
            }
            // Every entry begins at a multiple of eight.
            at += (header.dwSize as usize).next_multiple_of(8).max(8);
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Event { Move { x: i32, y: i32, absolute: bool }, Button, Finger, Key { vk: u16, down: bool } }

/// Decides what counts as somebody's hands. A mouse that trembles on the table does not.
#[derive(Default)]
struct Judge { path: i64, since: Option<Instant>, place: Option<(i32, i32)>, escape_down: bool, escape: Option<Instant> }

impl Judge {
    fn see(&mut self, event: Event, now: Instant) -> Option<Touch> {
        match event {
            Event::Move { x, y, absolute } => {
                // Touch pads of virtual machines and remote sessions tell the place in 65536 steps instead of the way.
                let way = if absolute {
                    let before = self.place.replace((x, y))?;
                    (x.abs_diff(before.0).max(y.abs_diff(before.1)) / 32) as i64
                } else { x.unsigned_abs() as i64 + y.unsigned_abs() as i64 };
                if self.since.is_none_or(|t| now - t > Duration::from_millis(500)) { (self.path, self.since) = (0, Some(now)); }
                self.path += way;
                (self.path >= 6).then_some(Touch::Hands)
            }
            Event::Button | Event::Finger => Some(Touch::Hands),
            Event::Key { vk: ESCAPE, down } => {
                // A held key repeats itself.
                let again = std::mem::replace(&mut self.escape_down, down);
                if !down || again { return None; }
                if self.escape.replace(now).is_some_and(|t| now - t < TWICE) { self.escape = None; return Some(Touch::EscapeTwice); }
                Some(Touch::Hands)
            }
            Event::Key { down, .. } => down.then_some(Touch::Hands),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration { Duration::from_millis(n) }
    fn key(vk: u16, down: bool) -> Event { Event::Key { vk, down } }

    #[test]
    fn escape_twice_in_a_row() {
        let (mut j, t) = (Judge::default(), Instant::now());
        assert_eq!(j.see(key(ESCAPE, true), t), Some(Touch::Hands));
        assert_eq!(j.see(key(ESCAPE, false), t + ms(60)), None);
        assert_eq!(j.see(key(ESCAPE, true), t + ms(250)), Some(Touch::EscapeTwice));
        assert_eq!(j.see(key(ESCAPE, false), t + ms(300)), None);
        // A third press begins anew.
        assert_eq!(j.see(key(ESCAPE, true), t + ms(400)), Some(Touch::Hands));
    }

    #[test]
    fn a_held_or_slow_escape_is_one_press() {
        let (mut j, t) = (Judge::default(), Instant::now());
        assert_eq!(j.see(key(ESCAPE, true), t), Some(Touch::Hands));
        for i in 1..20 { assert_eq!(j.see(key(ESCAPE, true), t + ms(30 * i)), None); }
        assert_eq!(j.see(key(ESCAPE, false), t + ms(610)), None);
        assert_eq!(j.see(key(ESCAPE, true), t + ms(700)), Some(Touch::Hands));
    }

    #[test]
    fn trembling_is_not_a_hand_but_a_slow_move_is() {
        let (mut j, t) = (Judge::default(), Instant::now());
        for i in 0..10 { assert_eq!(j.see(Event::Move { x: 1, y: 0, absolute: false }, t + ms(700 * i)), None); }
        let seen = (0..10).filter_map(|i| j.see(Event::Move { x: 1, y: -1, absolute: false }, t + ms(20_000 + 20 * i))).count();
        assert!(seen > 5);
    }

    #[test]
    fn absolute_devices_count_the_way_between_places() {
        let (mut j, t) = (Judge::default(), Instant::now());
        let at = |x, y| Event::Move { x, y, absolute: true };
        assert_eq!(j.see(at(30000, 30000), t), None);
        assert_eq!(j.see(at(30000, 30000), t + ms(10)), None);
        assert_eq!(j.see(at(30010, 30000), t + ms(20)), None);
        assert_eq!(j.see(at(31000, 30000), t + ms(30)), Some(Touch::Hands));
    }

    #[test]
    fn keys_count_when_they_go_down() {
        let (mut j, t) = (Judge::default(), Instant::now());
        assert_eq!(j.see(key(0x41, true), t), Some(Touch::Hands));
        assert_eq!(j.see(key(0x41, false), t), None);
        assert_eq!(j.see(Event::Button, t), Some(Touch::Hands));
        assert_eq!(j.see(Event::Finger, t), Some(Touch::Hands));
    }
}
