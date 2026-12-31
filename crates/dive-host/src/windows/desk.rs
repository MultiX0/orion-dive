//! The windows on the desktop: which there are and whose they are, how one comes to the front and how it is closed.

use std::{collections::HashMap, ffi::c_void, path::Path, ptr::null_mut, sync::{Mutex, OnceLock}, thread::sleep, time::{Duration, Instant}};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, ERROR_SUCCESS, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel},
        Storage::{EnhancedStorage::PKEY_AppUserModel_ID, FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW}, Packaging::Appx::GetApplicationUserModelId},
        System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess},
        UI::{
            Input::KeyboardAndMouse::IsWindowEnabled,
            Shell::{IShellItem, PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow}, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY},
            WindowsAndMessaging::{
                EnumWindows, FindWindowExW, GA_ROOT, GA_ROOTOWNER, GWL_EXSTYLE, GetAncestor, GetClassNameW, GetDlgItem, GetForegroundWindow, GetLastActivePopup, GetWindowLongPtrW, GetWindowRect,
                GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW, SW_RESTORE, SetForegroundWindow, ShowWindowAsync, SwitchToThisWindow, WM_CLOSE,
                WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WindowFromPoint,
            },
        },
    },
    core::{BOOL, BSTR, HSTRING, Owned, PWSTR, w},
};

use super::{input, lock, relative, stage, taken, wide};
use crate::{Rect, Window};

pub use crate::ADMIN;

/// Parts of the desktop itself that are windows only to the system.
const SCENERY: [&str; 5] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", stage::CLASS];

/// Parts of Windows whose names depend on the language, although rules have to recognise them. What is typed into the start menu can be a command too.
const PARTS: [(&str, &str); 5] = [("explorer", "File Explorer"), ("startmenuexperiencehost", "Start"), ("searchhost", "Start"), ("searchapp", "Start"), ("searchui", "Start")];

/// Programs that run commands and do not say so in their name, or only in some languages.
const SHELLS: [&str; 15] = ["windowsterminal", "putty", "kitty", "mintty", "hyper", "tabby", "warp", "rio", "ghostty", "conemu", "conemu64", "securecrt", "xshell", "termius", "wsl"];

#[derive(Default)]
pub struct Desk { names: Mutex<HashMap<String, String>> }

impl Desk {
    /// Open windows, the uppermost first.
    pub fn list(&self) -> Result<Vec<Window>> {
        let (front, mut all) = (front(), every()?);
        // The start menu and the search lie in a layer of their own that the system does not list.
        if let Some(f) = front && !all.contains(&f) { all.insert(0, f); }
        Ok(all.into_iter().filter(|w| if Some(*w) == front { is_shown(*w) && !is_scenery(*w) } else { is_of_the_user(*w) })
            .map(|w| Window { id: w.0 as usize as u64, title: title(w), app: self.program(w), front: Some(w) == front, rect: place(w) }).collect())
    }

    /// The name by which people know the program behind a window.
    pub fn program(&self, w: HWND) -> String {
        match class(w).as_str() {
            // Store apps live inside a frame that belongs to another program.
            "ApplicationFrameWindow" => model_of_window(w).and_then(|m| self.remember(&m, || shown_name(&m))).unwrap_or_else(|| title(w)),
            "ConsoleWindowClass" => format!("{} (terminal)", self.of_process(process(w))),
            "#32770" if runs_commands(w) => format!("{} (terminal)", title(w)),
            _ => self.of_process(process(w)),
        }
    }

    fn of_process(&self, pid: u32) -> String {
        let Some(handle) = open_process(pid) else { return String::new() };
        let Some(path) = path_of(&handle) else { return String::new() };
        self.remember(&path, || {
            let stem = Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let name = model_of_process(&handle).and_then(|m| shown_name(&m)).or_else(|| description(&path)).unwrap_or_else(|| stem.clone());
            Some(tidy(&name, &stem))
        }).unwrap_or_default()
    }

    fn remember(&self, key: &str, find: impl FnOnce() -> Option<String>) -> Option<String> {
        if let Some(name) = lock(&self.names).get(key) { return Some(name.clone()); }
        let name = find()?;
        lock(&self.names).insert(key.into(), name.clone());
        Some(name)
    }
}

/// The dialog behind Windows+R carries out whatever is typed into it. Its name depends on the language, its parts do not.
fn runs_commands(w: HWND) -> bool {
    const FIELD: i32 = 12298;
    unsafe { GetDlgItem(Some(w), FIELD) }.is_ok_and(|f| class(f).starts_with("ComboBox"))
}

/// Rules about commands look for the word terminal in the name, so everything that runs commands must carry it.
fn tidy(name: &str, stem: &str) -> String {
    let (name, stem) = (name.trim(), stem.to_lowercase());
    if let Some((_, name)) = PARTS.iter().find(|(file, _)| *file == stem) { return (*name).into(); }
    let name = if name.to_lowercase().ends_with(".exe") { &name[..name.len() - 4] } else { name };
    if SHELLS.contains(&stem.as_str()) && !name.to_lowercase().contains("terminal") { format!("{name} (terminal)") } else { name.into() }
}

fn every() -> Result<Vec<HWND>> {
    unsafe extern "system" fn note(w: HWND, all: LPARAM) -> BOOL {
        unsafe { (*(all.0 as *mut Vec<HWND>)).push(w); }
        true.into()
    }
    let mut all = Vec::with_capacity(256);
    unsafe { EnumWindows(Some(note), LPARAM(&raw mut all as isize)) }.context("the windows could not be listed")?;
    Ok(all)
}

/// Windows above the one in front that belong to the same program, such as open menus and lists.
pub fn above_front(front: HWND) -> Vec<HWND> {
    // The content of a store app belongs to another program than its frame.
    let inner = unsafe { FindWindowExW(Some(front), None, w!("Windows.UI.Core.CoreWindow"), None) }.map(process);
    let family = [process(front), inner.unwrap_or(0)];
    every().unwrap_or_default().into_iter().take_while(|w| *w != front)
        .filter(|w| is_shown(*w) && family.contains(&process(*w)) && !is_scenery(*w) && !class(*w).starts_with("tooltips_class") && has_size(*w)).take(4).collect()
}

pub fn front() -> Option<HWND> {
    let w = unsafe { GetForegroundWindow() };
    if w.is_invalid() { return None; }
    let root = unsafe { GetAncestor(w, GA_ROOT) };
    Some(if root.is_invalid() { w } else { root })
}

pub fn under(x: i32, y: i32) -> Option<HWND> {
    let w = unsafe { WindowFromPoint(POINT { x, y }) };
    if w.is_invalid() { return None; }
    let root = unsafe { GetAncestor(w, GA_ROOT) };
    Some(if root.is_invalid() { w } else { root })
}

pub fn title(w: HWND) -> String {
    let mut text = [0u16; 512];
    let n = unsafe { GetWindowTextW(w, &mut text) };
    String::from_utf16_lossy(&text[..n.clamp(0, 512) as usize])
}

pub fn class(w: HWND) -> String {
    let mut text = [0u16; 256];
    let n = unsafe { GetClassNameW(w, &mut text) };
    String::from_utf16_lossy(&text[..n.clamp(0, 256) as usize])
}

pub fn process(w: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
    pid
}

pub fn is_scenery(w: HWND) -> bool { SCENERY.contains(&class(w).as_str()) }

/// Visible in fact: windows on other virtual desktops and sleeping store apps only claim to be.
pub fn is_shown(w: HWND) -> bool {
    let mut cloaked = 0u32;
    let known = unsafe { DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32) };
    unsafe { IsWindowVisible(w) }.as_bool() && (known.is_err() || cloaked == 0)
}

fn has_size(w: HWND) -> bool { let r = place(w); r.w > 1 && r.h > 1 }

fn is_of_the_user(w: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(w, GWL_EXSTYLE) } as u32;
    let aside = style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 && style & WS_EX_APPWINDOW.0 == 0;
    // Overlays of games and screen recorders let every click through.
    let through = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0;
    !aside && style & through != through && is_shown(w) && !title(w).trim().is_empty() && !is_scenery(w) && class(w) != "Windows.UI.Core.CoreWindow" && (unsafe { IsIconic(w) }.as_bool() || has_size(w))
}

/// The visible outline of a window, without its invisible borders. Minimised windows have none.
pub fn place(w: HWND) -> Rect {
    if unsafe { IsIconic(w) }.as_bool() { return Rect::default(); }
    let mut r = RECT::default();
    let exact = unsafe { DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32) };
    if exact.is_err() && unsafe { GetWindowRect(w, &mut r) }.is_err() { return Rect::default(); }
    relative(r)
}

fn existing(id: u64) -> Result<HWND> {
    let w = HWND(id as usize as *mut c_void);
    if !unsafe { IsWindow(Some(w)) }.as_bool() { bail!("this window does not exist any more"); }
    Ok(w)
}

fn soon(limit: u64, done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > Duration::from_millis(limit) { return false; }
        sleep(Duration::from_millis(10));
    }
    true
}

pub fn focus(id: u64) -> Result<()> {
    let w = existing(id)?;
    let small = || unsafe { IsIconic(w) }.as_bool();
    if small() {
        // A program that hangs would hold us up, so the window is only asked to come back.
        if !unsafe { ShowWindowAsync(w, SW_RESTORE) }.as_bool() && above_us(w) { bail!(ADMIN); }
        soon(800, || !small());
    }
    // While a question is open, the window behind it cannot be used.
    let goal = question(w).unwrap_or(w);
    let done = || front() == Some(goal) && !small();
    if done() { return Ok(()); }
    // Windows keeps programs in the background from pushing windows forward, unless the last input came from them.
    for way in 0..3 {
        match way {
            0 => { input::touch(); let _ = unsafe { SetForegroundWindow(goal) }; }
            1 => input::with_alt(|| { let _ = unsafe { SetForegroundWindow(goal) }; }),
            _ => unsafe { SwitchToThisWindow(goal, true) },
        }
        if soon(250, done) { return Ok(()); }
    }
    // Some programs put another window of theirs forward instead.
    let family = |w| unsafe { GetAncestor(w, GA_ROOTOWNER) };
    if !small() && front().is_some_and(|f| family(f) == family(w)) { return Ok(()); }
    if front().is_some_and(above_us) { bail!("the window in front belongs to a program with administrator rights and does not make room"); }
    bail!("Windows did not let this window come to the front");
}

/// The window that waits for an answer before this one can be used again.
fn question(w: HWND) -> Option<HWND> {
    if unsafe { IsWindowEnabled(w) }.as_bool() { return None; }
    let popup = unsafe { GetLastActivePopup(w) };
    (popup != w && !popup.is_invalid() && is_shown(popup)).then_some(popup)
}

pub fn close(id: u64) -> Result<()> {
    let w = existing(id)?;
    if let Some(q) = question(w) { bail!("this window waits for an answer in \"{}\"", title(q)); }
    match unsafe { PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)) } {
        Err(e) if e.code() == E_ACCESSDENIED => bail!(ADMIN),
        done => done.context("the window could not be closed"),
    }
}

/// Closes the windows of a program, which lets it save its work. One without windows is ended.
pub fn end(pid: u32) -> bool {
    if pid <= 4 || pid == std::process::id() { return false; }
    let mine: Vec<HWND> = every().unwrap_or_default().into_iter().filter(|w| process(*w) == pid && unsafe { IsWindowVisible(*w) }.as_bool() && !is_scenery(*w)).collect();
    if mine.iter().any(|w| unsafe { PostMessageW(Some(*w), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()) { return true; }
    unsafe { OpenProcess(PROCESS_TERMINATE, false, pid).is_ok_and(|h| TerminateProcess(*Owned::new(h), 1).is_ok()) }
}

fn open_process(pid: u32) -> Option<Owned<HANDLE>> {
    if pid == 0 { return None; }
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(|h| Owned::new(h)) }
}

fn path_of(process: &HANDLE) -> Option<String> {
    let mut text = vec![0u16; 32768];
    let mut n = text.len() as u32;
    unsafe { QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut n) }.ok()?;
    Some(String::from_utf16_lossy(&text[..n as usize]))
}

/// Trust that Windows puts into a program: 0x2000 for ordinary ones, 0x3000 for administrators.
fn trust(process: HANDLE) -> Option<u32> {
    let mut token = HANDLE::default();
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = Owned::new(token);
        let (mut label, mut n) = ([0u64; 16], 0);
        GetTokenInformation(*token, TokenIntegrityLevel, Some(label.as_mut_ptr().cast()), size_of_val(&label) as u32, &mut n).ok()?;
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = (*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, last as u32))
    }
}

/// Whether Windows blocks our input to this window without telling us.
pub fn above_us(w: HWND) -> bool {
    let pid = process(w);
    if pid == 0 || pid == std::process::id() { return false; }
    static OWN: OnceLock<Option<u32>> = OnceLock::new();
    let Some(own) = *OWN.get_or_init(|| trust(unsafe { GetCurrentProcess() })) else { return false };
    // A program that does not even show its rights has more of them.
    open_process(pid).and_then(|h| trust(*h)).is_none_or(|t| t > own) && unsafe { IsWindow(Some(w)) }.as_bool()
}

fn model_of_window(w: HWND) -> Option<String> {
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(w) }.ok()?;
    let value = unsafe { store.GetValue(&PKEY_AppUserModel_ID) }.ok()?;
    BSTR::try_from(&value).ok().map(|s| s.to_string()).filter(|s| !s.is_empty())
}

fn model_of_process(process: &HANDLE) -> Option<String> {
    let mut text = [0u16; 256];
    let mut n = text.len() as u32;
    (unsafe { GetApplicationUserModelId(*process, &mut n, Some(PWSTR(text.as_mut_ptr()))) } == ERROR_SUCCESS).then(|| wide(&text))
}

/// The name of a store app in the start menu.
fn shown_name(model: &str) -> Option<String> {
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{model}")), None) }.ok()?;
    unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().map(taken).filter(|n| !n.is_empty())
}

/// The description that a program file carries.
pub fn description(path: &str) -> Option<String> {
    let file = HSTRING::from(path);
    let size = unsafe { GetFileVersionInfoSizeW(&file, None) };
    if size == 0 { return None; }
    let mut block = vec![0u32; (size as usize).div_ceil(4)];
    unsafe { GetFileVersionInfoW(&file, None, size, block.as_mut_ptr().cast()) }.ok()?;
    // The length counts bytes for the list of languages and characters for texts.
    let find = |name: &str, unit: usize| -> Option<&[u16]> {
        let (mut at, mut n) = (null_mut::<c_void>(), 0u32);
        let found = unsafe { VerQueryValueW(block.as_ptr().cast(), &HSTRING::from(name), &mut at, &mut n) }.as_bool() && !at.is_null() && n > 0;
        found.then(|| unsafe { std::slice::from_raw_parts(at.cast::<u16>(), n as usize / unit) })
    };
    let languages: Vec<String> = find("\\VarFileInfo\\Translation", 2).unwrap_or_default().chunks_exact(2).map(|p| format!("{:04x}{:04x}", p[0], p[1])).collect();
    languages.iter().map(String::as_str).chain(["040904b0", "040904e4", "000004b0"])
        .find_map(|l| find(&format!("\\StringFileInfo\\{l}\\FileDescription"), 1).map(wide).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_tidy() {
        assert_eq!(tidy("Notepad.exe", "Notepad"), "Notepad");
        assert_eq!(tidy(" Registry Editor ", "regedit"), "Registry Editor");
        assert_eq!(tidy("SSH, Telnet, Rlogin, and SUPDUP client", "PuTTY"), "SSH, Telnet, Rlogin, and SUPDUP client (terminal)");
        assert_eq!(tidy("Terminal", "mintty"), "Terminal");
        assert_eq!((tidy("Suche", "SearchHost"), tidy("Explorateur Windows", "explorer")), ("Start".into(), "File Explorer".into()));
    }
}
