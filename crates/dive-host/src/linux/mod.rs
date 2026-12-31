//! Linux, with a Wayland desktop or with an X11 screen. What both have in common lies here.

mod access;
mod devices;
mod media;
mod memory;
mod programs;
mod session;
mod wayland;
mod x11;

use std::{process::Command, sync::{Mutex, MutexGuard, PoisonError}};

use anyhow::{Context, Result, bail};

pub(crate) use programs::known_folder;
use crate::{Impossible, Machine, Power};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(PoisonError::into_inner) }

/// Tests that change the environment of this process take turns.
#[cfg(test)]
static TURN: Mutex<()> = Mutex::new(());

/// A Wayland desktop has an X server as well, for older programs. It shows nothing but their windows, so it is asked only when there is no other.
pub fn this_machine() -> Result<Box<dyn Machine>> {
    let set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    if set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET") {
        match wayland::Wayland::new() {
            Ok(m) => return Ok(Box::new(m)),
            // The name can be left over from a session that has ended. A desktop that answers and refuses is another matter.
            Err(e) if e.is::<Impossible>() || !set("DISPLAY") => return Err(e),
            Err(e) => eprintln!("the Wayland desktop does not answer: {e:#}"),
        }
    }
    if !set("DISPLAY") { bail!(Impossible::NoScreen) }
    Ok(Box::new(x11::X11::new()?))
}

fn power(action: Power) -> Result<()> {
    let (program, args): (&str, &[&str]) = match action {
        Power::Shutdown => ("systemctl", &["poweroff"]),
        Power::Restart => ("systemctl", &["reboot"]),
        Power::Sleep => ("systemctl", &["suspend"]),
        Power::Lock => ("loginctl", &["lock-session"]),
    };
    let done = Command::new(program).args(args).output().with_context(|| format!("{program} is missing"))?;
    if !done.status.success() { bail!("{}", String::from_utf8_lossy(&done.stderr).trim()); }
    Ok(())
}
