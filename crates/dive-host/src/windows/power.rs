//! Shutting down, sleeping, locking, and keeping the computer awake.

use std::{sync::Mutex, time::{Duration, Instant}};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_SHUTDOWN_IN_PROGRESS, ERROR_SHUTDOWN_USERS_LOGGED_ON, ERROR_SUCCESS, HANDLE, LPARAM, WIN32_ERROR, WPARAM},
        Security::{AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY},
        System::{
            Power::{GetPwrCapabilities, PowerClearRequest, PowerCreateRequest, PowerRequestExecutionRequired, PowerRequestSystemRequired, PowerSetRequest, SYSTEM_POWER_CAPABILITIES, SetSuspendState},
            RemoteDesktop::{WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx},
            Shutdown::{
                InitiateShutdownW, LockWorkStation, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER, SHUTDOWN_ARSO, SHUTDOWN_FLAGS, SHUTDOWN_HYBRID, SHUTDOWN_POWEROFF, SHUTDOWN_RESTART,
                SHUTDOWN_RESTARTAPPS,
            },
            SystemServices::POWER_REQUEST_CONTEXT_VERSION,
            Threading::{GetCurrentProcess, OpenProcessToken, POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, SC_MONITORPOWER, SendMessageW, WINDOW_EX_STYLE, WM_SYSCOMMAND, WS_POPUP},
    },
    core::{Owned, PWSTR, w},
};

use super::lock;
use crate::{Closed, Power};

pub fn act(action: Power) -> Result<()> {
    match action {
        Power::Lock => lock_screen(),
        Power::Sleep => fall_asleep(),
        Power::Shutdown => end(SHUTDOWN_POWEROFF | SHUTDOWN_HYBRID),
        // Signed in again and locked, the computer can be reached after the restart without anybody sitting there.
        Power::Restart => end(SHUTDOWN_RESTART | SHUTDOWN_RESTARTAPPS | SHUTDOWN_ARSO).or_else(|_| end(SHUTDOWN_RESTART | SHUTDOWN_RESTARTAPPS)),
    }
}

/// The last answer to whether the computer is locked. Windows takes up to 50 ms for it.
static LAST: Mutex<Option<(bool, Instant)>> = Mutex::new(None);

pub fn lock_screen() -> Result<()> {
    *lock(&LAST) = None;
    unsafe { LockWorkStation() }.context("the computer could not be locked")
}

/// Fails while the computer is locked. As long as the lock screen shows its clock, it has a picture like everything else, and it swallows input without a word.
/// An answer that is no older than `age` will do.
pub fn unlocked(age: Duration) -> Result<()> {
    let mut last = lock(&LAST);
    let locked = match *last { Some((locked, when)) if when.elapsed() < age => locked, _ => { let locked = is_locked(); *last = Some((locked, Instant::now())); locked } };
    if locked { bail!(Closed::Locked) }
    Ok(())
}

pub fn is_locked() -> bool {
    let (mut data, mut n) = (PWSTR::null(), 0);
    unsafe {
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut data, &mut n).is_err() || data.is_null() { return false; }
        let info = (n as usize >= size_of::<WTSINFOEXW>()).then(|| data.0.cast::<WTSINFOEXW>().read_unaligned());
        WTSFreeMemory(data.0.cast());
        info.is_some_and(|i| i.Level == 1 && i.Data.WTSInfoExLevel1.SessionFlags as u32 == WTS_SESSIONSTATE_LOCK)
    }
}

/// Programs with unsaved work may still object, as when somebody chooses it in the start menu.
fn end(how: SHUTDOWN_FLAGS) -> Result<()> {
    allow()?;
    match WIN32_ERROR(unsafe { InitiateShutdownW(None, None, 0, how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) }) {
        ERROR_SUCCESS | ERROR_SHUTDOWN_IN_PROGRESS => Ok(()),
        ERROR_SHUTDOWN_USERS_LOGGED_ON => bail!("somebody else is signed in to this computer too and could lose unsaved work"),
        ERROR_ACCESS_DENIED => bail!("this account is not allowed to shut the computer down"),
        e => Err(windows::core::Error::from(e.to_hresult())).context("Windows refused to shut down"),
    }
}

/// The right to shut down is there for every user, but switched off until a program asks for it.
fn allow() -> Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let token = Owned::new(token);
        let mut right = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Attributes: SE_PRIVILEGE_ENABLED, ..Default::default() }] };
        LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut right.Privileges[0].Luid)?;
        AdjustTokenPrivileges(*token, false, Some(&right), 0, None, None)?;
    }
    Ok(())
}

fn fall_asleep() -> Result<()> {
    let mut can = SYSTEM_POWER_CAPABILITIES::default();
    if !unsafe { GetPwrCapabilities(&mut can) } { bail!("Windows does not say whether this computer can sleep"); }
    if !(can.SystemS1 || can.SystemS2 || can.SystemS3 || can.AoAc) { bail!("this computer has no sleep mode"); }
    allow()?;
    std::thread::Builder::new().name("sleep".into()).spawn(move || {
        // The answer still has to reach the person who asked.
        std::thread::sleep(Duration::from_millis(700));
        // Computers that sleep like a phone do so as soon as their screen is off, and know no other way.
        if can.AoAc { screen_off() } else if !unsafe { SetSuspendState(false, false, false) } { eprintln!("the computer does not sleep: {}", windows::core::Error::from_thread()); }
    })?;
    Ok(())
}

fn screen_off() {
    const OFF: isize = 2;
    unsafe {
        let Ok(window) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) else { return };
        SendMessageW(window, WM_SYSCOMMAND, Some(WPARAM(SC_MONITORPOWER as usize)), Some(LPARAM(OFF)));
        let _ = DestroyWindow(window);
    }
}

/// Keeps the computer from falling asleep on its own for as long as it exists.
pub struct Awake(HANDLE);

// A handle may be used from every thread.
unsafe impl Send for Awake {}

impl Awake {
    pub fn new() -> Result<Self> {
        let reason = w!("Orion Dive is being used from another device");
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION, Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING, Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(reason.as_ptr().cast_mut()) },
        };
        unsafe {
            let request = Self(PowerCreateRequest(&context).context("Windows gives no power request")?);
            PowerSetRequest(request.0, PowerRequestSystemRequired).context("the computer cannot be kept awake")?;
            // Computers that sleep like a phone would stop this program while the screen is dark.
            let _ = PowerSetRequest(request.0, PowerRequestExecutionRequired);
            Ok(request)
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        unsafe {
            for kind in [PowerRequestExecutionRequired, PowerRequestSystemRequired] { let _ = PowerClearRequest(self.0, kind); }
            let _ = CloseHandle(self.0);
        }
    }
}
