//! Hears the real keyboards, mice and touch screens from the kernel. Input of our own never comes by here, because it is handed to the desktop and not to a device.
//! Only members of the group `input` may read them. On Raspberry Pi OS the first user is one, on most other systems nobody is.

use std::{fs::File, io::Read, os::{fd::AsFd, unix::fs::OpenOptionsExt}, path::{Path, PathBuf}, time::{Duration, Instant}};

use anyhow::{Result, bail};
use rustix::{event::{PollFd, PollFlags, Timespec, poll}, fs::{OFlags, inotify}};

use crate::Touch;

const FOLDER: &str = "/dev/input";
/// Whoever listens needs to know that hands are there, not how often.
const REST: Duration = Duration::from_millis(100);

/// One message of the kernel: a time that nobody needs here, then the kind, the code and the value.
const MESSAGE: usize = size_of::<usize>() * 2 + 8;

struct Device { path: PathBuf, file: File }

/// Everything that may be read. Joysticks and the like are among them, and they are hands as well.
fn open(known: &[Device]) -> Vec<Device> {
    let Ok(all) = std::fs::read_dir(FOLDER) else { return Vec::new() };
    all.flatten().map(|e| e.path()).filter(|p| is_event(p) && known.iter().all(|k| k.path != *p)).filter_map(|path| {
        let file = File::options().read(true).custom_flags((OFlags::NONBLOCK | OFlags::CLOEXEC).bits() as i32).open(&path).ok()?;
        Some(Device { path, file })
    }).collect()
}

fn is_event(p: &Path) -> bool { p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("event")) }

/// Calls `f` for as long as `wanted` says yes.
pub fn start(f: impl Fn(Touch) + Send + 'static, wanted: impl Fn() -> bool + Send + 'static) -> Result<()> {
    let mut devices = open(&[]);
    if devices.is_empty() { bail!("this account may not read the keyboard and the mouse"); }
    let news = inotify::init(inotify::CreateFlags::NONBLOCK | inotify::CreateFlags::CLOEXEC)?;
    // A new device can be read only after its rights have been set.
    inotify::add_watch(&news, FOLDER, inotify::WatchFlags::CREATE | inotify::WatchFlags::ATTRIB)?;
    std::thread::Builder::new().name("hands".into()).spawn(move || {
        let mut judge = Judge::default();
        let mut told: Option<Instant> = None;
        let mut buffer = [0; MESSAGE * 64];
        while wanted() {
            let ready: Vec<bool> = {
                let mut all: Vec<PollFd> = devices.iter().map(|d| PollFd::from_borrowed_fd(d.file.as_fd(), PollFlags::IN)).collect();
                all.push(PollFd::from_borrowed_fd(news.as_fd(), PollFlags::IN));
                if poll(&mut all, Some(&Timespec { tv_sec: 2, tv_nsec: 0 })).is_err() { continue; }
                all.iter().map(|p| !p.revents().is_empty()).collect()
            };
            let mut gone = Vec::new();
            for (d, _) in devices.iter_mut().zip(&ready).filter(|(_, r)| **r) {
                loop {
                    match d.file.read(&mut buffer) {
                        Ok(n) if n > 0 => for m in buffer[..n].chunks_exact(MESSAGE) {
                            let now = Instant::now();
                            let Some(touch) = Event::read(m).and_then(|e| judge.see(e, now)) else { continue };
                            if touch == Touch::Hands && told.is_some_and(|t| now - t < REST) { continue; }
                            told = Some(now);
                            f(touch);
                        },
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        // Pulled out.
                        _ => { gone.push(d.path.clone()); break; }
                    }
                }
            }
            devices.retain(|d| !gone.contains(&d.path));
            if ready.last() == Some(&true) {
                while rustix::io::read(&news, &mut buffer).is_ok_and(|n| n > 0) {}
                let new = open(&devices);
                devices.extend(new);
            }
            // Fast mice report a thousand times a second. In portions they cost next to nothing.
            std::thread::sleep(Duration::from_millis(15));
        }
    })?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event { Move(i32), Press, Escape(bool) }

impl Event {
    fn read(m: &[u8]) -> Option<Self> {
        let m = &m[MESSAGE - 8..];
        let (kind, code, value) = (u16::from_ne_bytes([m[0], m[1]]), u16::from_ne_bytes([m[2], m[3]]), i32::from_ne_bytes([m[4], m[5], m[6], m[7]]));
        match (kind, code, value) {
            // Keys and buttons. A key that is held down repeats itself with a two.
            (1, 1, 0 | 1) => Some(Event::Escape(value == 1)),
            (1, 1, _) => None,
            (1, _, 1) => Some(Event::Press),
            // The mouse on its way, and its wheels.
            (2, 0 | 1, _) => Some(Event::Move(value)),
            (2, 6 | 8, _) => Some(Event::Press),
            // A finger comes down on a screen that tells several of them apart.
            (3, 0x39, 0..) => Some(Event::Press),
            _ => None,
        }
    }
}

/// Decides what counts as somebody's hands. A mouse that trembles on the table does not.
#[derive(Default)]
struct Judge { path: u32, since: Option<Instant>, escape: Option<Instant> }

impl Judge {
    fn see(&mut self, event: Event, now: Instant) -> Option<Touch> {
        match event {
            Event::Move(way) => {
                if self.since.is_none_or(|t| now - t > Duration::from_millis(500)) { (self.path, self.since) = (0, Some(now)); }
                self.path += way.unsigned_abs();
                (self.path >= 6).then_some(Touch::Hands)
            }
            Event::Press => Some(Touch::Hands),
            Event::Escape(false) => None,
            Event::Escape(true) => {
                if self.escape.replace(now).is_some_and(|t| now - t < Duration::from_millis(600)) { self.escape = None; return Some(Touch::EscapeTwice); }
                Some(Touch::Hands)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: u16, code: u16, value: i32) -> Vec<u8> { [vec![7; MESSAGE - 8], kind.to_ne_bytes().into(), code.to_ne_bytes().into(), value.to_ne_bytes().into()].concat() }
    fn ms(n: u64) -> Duration { Duration::from_millis(n) }

    #[test]
    fn messages_of_the_kernel_are_understood() {
        let read = |kind, code, value| Event::read(&message(kind, code, value));
        assert_eq!(read(1, 1, 1), Some(Event::Escape(true)));
        assert_eq!(read(1, 30, 1), Some(Event::Press));
        assert_eq!(read(1, 0x110, 1), Some(Event::Press));
        assert_eq!((read(1, 30, 0), read(1, 30, 2), read(1, 1, 2)), (None, None, None));
        assert_eq!((read(2, 0, -4), read(2, 8, 1)), (Some(Event::Move(-4)), Some(Event::Press)));
        // A finger that comes and one that goes, an acceleration, a lid.
        assert_eq!((read(3, 0x39, 12), read(3, 0x39, -1), read(3, 0, 500), read(5, 0, 1)), (Some(Event::Press), None, None, None));
    }

    #[test]
    fn escape_twice_in_a_row() {
        let (mut j, t) = (Judge::default(), Instant::now());
        assert_eq!(j.see(Event::Escape(true), t), Some(Touch::Hands));
        assert_eq!(j.see(Event::Escape(false), t + ms(60)), None);
        assert_eq!(j.see(Event::Escape(true), t + ms(250)), Some(Touch::EscapeTwice));
        // A third press begins anew, and two slow ones are no pair.
        assert_eq!(j.see(Event::Escape(true), t + ms(400)), Some(Touch::Hands));
        assert_eq!(j.see(Event::Escape(true), t + ms(1100)), Some(Touch::Hands));
    }

    #[test]
    fn trembling_is_not_a_hand_but_a_slow_move_is() {
        let (mut j, t) = (Judge::default(), Instant::now());
        for i in 0..10 { assert_eq!(j.see(Event::Move(1), t + ms(700 * i)), None); }
        assert!((0..20).filter_map(|i| j.see(Event::Move(-1), t + ms(20_000 + 20 * i))).count() > 5);
    }
}
