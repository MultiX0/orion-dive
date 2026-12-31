//! What this program shows itself: a thin frame around the screen, and messages in the notification area.
//! Windows belong to the thread that made them, so both live on one of their own.

use std::{ffi::c_void, sync::{Mutex, mpsc}, thread::JoinHandle, time::Duration};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{CreateSolidBrush, MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Shell::{
                ExtractIconExW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK,
                NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HICON, HWND_TOPMOST, IDI_INFORMATION, KillTimer, LWA_ALPHA, LoadIconW, MSG, PostMessageW,
                RegisterClassExW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSENDCHANGING, SWP_NOSIZE, SetLayeredWindowAttributes, SetTimer, SetWindowDisplayAffinity, SetWindowPos,
                ShowWindow, WDA_EXCLUDEFROMCAPTURE, WM_APP, WM_DISPLAYCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::HSTRING,
};

use super::{Pixels, lock, screen};
use crate::Rect;

pub const CLASS: &str = "OrionDiveFrame";

/// Blue, green and red, the other way round than in the design.
const COLOUR: COLORREF = COLORREF(0x00d8_cca8);
const THICK: i32 = 3;

// Messages to our own thread.
const ORDER: u32 = WM_APP + 1;
const ICON: u32 = WM_APP + 2;
const NEW_SCREEN: u32 = WM_APP + 3;
const NOTE_OVER: u32 = WM_APP + 4;

const RAISE: usize = 1;
const REMOVE_NOTE: usize = 2;

enum Order { Frame(bool), Note(String, String), End }

type Orders = mpsc::Receiver<(Order, mpsc::Sender<Result<()>>)>;

struct Worker { orders: mpsc::Sender<(Order, mpsc::Sender<Result<()>>)>, window: isize, thread: JoinHandle<()> }

#[derive(Default)]
pub struct Stage { worker: Mutex<Option<Worker>> }

impl Stage {
    pub fn frame(&self, on: bool) -> Result<()> {
        if !on && lock(&self.worker).is_none() { return Ok(()); }
        self.ask(Order::Frame(on))
    }

    pub fn note(&self, title: &str, text: &str) -> Result<()> { self.ask(Order::Note(title.into(), text.into())) }

    fn ask(&self, order: Order) -> Result<()> {
        let mut worker = lock(&self.worker);
        if worker.as_ref().is_none_or(|w| w.thread.is_finished()) { *worker = Some(start()?); }
        let Some(w) = worker.as_ref() else { bail!("the window thread did not start") };
        let (tell, answer) = mpsc::channel();
        w.orders.send((order, tell)).ok().context("the window thread has ended")?;
        wake(w.window)?;
        answer.recv_timeout(Duration::from_secs(4)).unwrap_or_else(|_| bail!("the window thread did not answer"))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let Some(w) = lock(&self.worker).take() else { return };
        if w.orders.send((Order::End, mpsc::channel().0)).is_ok() && wake(w.window).is_ok() { let _ = w.thread.join(); }
    }
}

fn wake(window: isize) -> Result<()> { Ok(unsafe { PostMessageW(Some(HWND(window as *mut c_void)), ORDER, WPARAM(0), LPARAM(0)) }?) }

fn start() -> Result<Worker> {
    let (orders, inbox) = mpsc::channel();
    let (tell, ready) = mpsc::channel();
    let thread = std::thread::Builder::new().name("stage".into()).spawn(move || {
        let _pixels = Pixels::real();
        match prepare() {
            Ok((control, instance)) => { let _ = tell.send(Ok(control.0 as isize)); run(control, instance, &inbox); }
            Err(e) => { let _ = tell.send(Err(e)); }
        }
    })?;
    let window = ready.recv().context("the window thread ended early")??;
    Ok(Worker { orders, window, thread })
}

/// Registers the kind of window and makes one that is never shown. It hears about changes of the screen, which windows without a place do not.
fn prepare() -> Result<(HWND, HINSTANCE)> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = HSTRING::from(CLASS);
        let kind = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(answer), hInstance: instance, hbrBackground: CreateSolidBrush(COLOUR), lpszClassName: windows::core::PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        // It fails when the kind is there from an earlier thread, and then the next call still works.
        RegisterClassExW(&kind);
        let control = CreateWindowExW(WS_EX_TOOLWINDOW, &class, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None).context("no window could be made")?;
        Ok((control, instance))
    }
}

/// Other programs send some messages straight here. They are handed on to the loop, which knows what is on show.
unsafe extern "system" fn answer(w: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    let hand_on = match message {
        WM_DISPLAYCHANGE => Some(NEW_SCREEN),
        ICON if matches!(b.0 as u32, NIN_BALLOONTIMEOUT | NIN_BALLOONUSERCLICK | NIN_BALLOONHIDE) => Some(NOTE_OVER),
        _ => None,
    };
    unsafe {
        if let Some(m) = hand_on { let _ = PostMessageW(Some(w), m, WPARAM(0), LPARAM(0)); }
        DefWindowProcW(w, message, a, b)
    }
}

fn run(control: HWND, instance: HINSTANCE, orders: &Orders) {
    let mut frame: Vec<HWND> = Vec::new();
    let (mut note, mut icon) = (false, None);
    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
        match (m.hwnd == control, m.message) {
            (true, ORDER) => for (order, reply) in orders.try_iter() {
                let done = match order {
                    Order::Frame(on) => show_frame(control, instance, &mut frame, on),
                    Order::Note(title, text) => show_note(control, *icon.get_or_insert_with(own_icon), &title, &text, &mut note),
                    Order::End => {
                        for w in frame.drain(..) { let _ = unsafe { DestroyWindow(w) }; }
                        remove_note(control, &mut note);
                        let _ = unsafe { DestroyWindow(control) };
                        return;
                    }
                };
                let _ = reply.send(done);
            },
            (true, NEW_SCREEN) => arrange(&frame),
            (true, NOTE_OVER) => remove_note(control, &mut note),
            (true, WM_TIMER) if m.wParam.0 == REMOVE_NOTE => remove_note(control, &mut note),
            // The task bar and other programs also want to be on top.
            (true, WM_TIMER) if m.wParam.0 == RAISE => for w in &frame {
                let _ = unsafe { SetWindowPos(*w, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING) };
            },
            _ => { unsafe { DispatchMessageW(&m) }; }
        }
    }
}

fn show_frame(control: HWND, instance: HINSTANCE, frame: &mut Vec<HWND>, on: bool) -> Result<()> {
    unsafe {
        if !on {
            for w in frame.drain(..) { let _ = DestroyWindow(w); }
            let _ = KillTimer(Some(control), RAISE);
            return Ok(());
        }
        if !frame.is_empty() { return Ok(()); }
        // Layered and transparent together let clicks through to other programs.
        let style = WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        for _ in 0..4 {
            let w = CreateWindowExW(style, &HSTRING::from(CLASS), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None).context("the frame could not be made")?;
            frame.push(w);
            SetLayeredWindowAttributes(w, COLORREF(0), 255, LWA_ALPHA)?;
            // Before Windows 10 version 2004 captures show a black line instead.
            if let Err(e) = SetWindowDisplayAffinity(w, WDA_EXCLUDEFROMCAPTURE) { eprintln!("the frame will be visible in pictures of the screen: {e}"); }
        }
        arrange(frame);
        for w in frame.iter() { let _ = ShowWindow(*w, SW_SHOWNOACTIVATE); }
        SetTimer(Some(control), RAISE, 2000, None);
    }
    Ok(())
}

fn arrange(frame: &[HWND]) {
    let (s, mut dpi, mut same) = (screen(), 96, 96);
    let _ = unsafe { GetDpiForMonitor(MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY), MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
    for (w, r) in frame.iter().zip(bars(s.right - s.left, s.bottom - s.top, (THICK * dpi as i32 + 48) / 96)) {
        let _ = unsafe { SetWindowPos(*w, Some(HWND_TOPMOST), s.left + r.x, s.top + r.y, r.w, r.h, SWP_NOACTIVATE) };
    }
}

/// Four lines along the edges that do not lie on each other.
fn bars(w: i32, h: i32, thick: i32) -> [Rect; 4] {
    let t = thick.max(1);
    [Rect { x: 0, y: 0, w, h: t }, Rect { x: 0, y: h - t, w, h: t }, Rect { x: 0, y: t, w: t, h: h - 2 * t }, Rect { x: w - t, y: t, w: t, h: h - 2 * t }]
}

fn note_data(control: HWND) -> NOTIFYICONDATAW { NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: control, uID: 1, ..Default::default() } }

fn show_note(control: HWND, icon: HICON, title: &str, text: &str, there: &mut bool) -> Result<()> {
    let mut data = note_data(control);
    if !*there {
        data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        (data.uCallbackMessage, data.hIcon) = (ICON, icon);
        fill(&mut data.szTip, "Orion Dive");
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() { bail!("the notification area does not answer"); }
        *there = true;
    }
    data.uFlags = NIF_INFO;
    (data.dwInfoFlags, data.hBalloonIcon) = (NIIF_USER | NIIF_LARGE_ICON, icon);
    fill(&mut data.szInfoTitle, title);
    // An empty text would remove the message instead of showing it.
    fill(&mut data.szInfo, if text.trim().is_empty() { " " } else { text });
    // The message goes when the icon goes, so the icon stays until it has been read.
    unsafe { SetTimer(Some(control), REMOVE_NOTE, 15_000, None) };
    if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() { bail!("the message could not be shown"); }
    Ok(())
}

fn remove_note(control: HWND, there: &mut bool) {
    if !std::mem::take(there) { return; }
    unsafe {
        let _ = KillTimer(Some(control), REMOVE_NOTE);
        let _ = Shell_NotifyIconW(NIM_DELETE, &note_data(control));
    }
}

fn own_icon() -> HICON {
    let mut icon = HICON::default();
    if let Ok(file) = std::env::current_exe() { unsafe { ExtractIconExW(&HSTRING::from(file.as_os_str()), 0, Some(&mut icon), None, 1) }; }
    if icon.is_invalid() { unsafe { LoadIconW(None, IDI_INFORMATION) }.unwrap_or_default() } else { icon }
}

/// Copies as much text as fits, without tearing a character apart, and always leaves a zero at the end.
fn fill(place: &mut [u16], text: &str) {
    let mut n = 0;
    for c in text.chars() {
        if n + c.len_utf16() >= place.len() { break; }
        n += c.encode_utf16(&mut place[n..]).len();
    }
    place[n..].fill(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_covers_the_edges_once() {
        let (w, h) = (40, 30);
        for t in [1, 3, 5] {
            let bars = bars(w, h, t);
            for y in 0..h { for x in 0..w {
                let edge = x < t || y < t || x >= w - t || y >= h - t;
                assert_eq!(bars.iter().filter(|b| b.contains(x, y)).count(), edge as usize, "{x},{y} with {t}");
            } }
        }
    }

    #[test]
    fn long_texts_are_cut_between_characters() {
        let mut place = [7u16; 6];
        fill(&mut place, "abc🚀🚀");
        assert_eq!(place, [97, 98, 99, 0xd83d, 0xde80, 0]);
        fill(&mut place, "abcd🚀");
        assert_eq!(place, [97, 98, 99, 100, 0, 0]);
        fill(&mut place, "");
        assert_eq!(place, [0; 6]);
    }
}
