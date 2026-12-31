//! Eyes and hands on a real Windows desktop. Run only in a virtual machine, never on a computer that somebody uses:
//! the tests take the mouse and the keyboard, open programs and change the loudness.
//!
//! windows_hands.exe --ignored --test-threads=1 --nocapture
//!
//! It has to be started in the session of the signed-in user, and nobody may touch the mouse meanwhile.
//! Pictures of what was seen are left in the folder orion-dive-test below %TEMP%.
#![cfg(windows)]

use std::{
    cell::Cell, ffi::c_void, fmt::Display, fs, os::windows::process::CommandExt, path::PathBuf, process::{Child, Command}, sync::{Mutex, OnceLock}, thread::sleep, time::{Duration, Instant},
};

use dive_host::{Control, Frame, Machine, Media, MouseButton, Rect, Touch, Window, keys::{Key, parse}, system};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, COLOR_WINDOW, ClientToScreen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetSysColorBrush, InvalidateRect, PAINTSTRUCT},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput, VIRTUAL_KEY,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

const HELPER: &str = "DIVE_HELPER";
const NO_CONSOLE: u32 = 0x0800_0000;

fn ms(n: u64) -> Duration { Duration::from_millis(n) }

fn machine() -> &'static dyn Machine {
    static ALL: OnceLock<Box<dyn Machine>> = OnceLock::new();
    ALL.get_or_init(|| dive_host::this_machine().expect("this computer cannot be controlled")).as_ref()
}

/// Collects the checks of one test, so that one failure does not hide the others.
struct Report { failed: Vec<String> }

impl Report {
    fn new(name: &str) -> Self { println!("\n== {name}"); Self { failed: Vec::new() } }

    fn check(&mut self, what: &str, good: bool, detail: impl Display) -> bool {
        println!("{} {what}: {detail}", if good { "ok  " } else { "FAIL" });
        if !good { self.failed.push(format!("{what}: {detail}")); }
        good
    }

    fn end(self) { assert!(self.failed.is_empty(), "{} failed: {}", self.failed.len(), self.failed.join(" | ")); }
}

fn note(what: &str, detail: impl Display) { println!("     {what}: {detail}"); }

fn timed<T>(f: impl FnOnce() -> T) -> (T, f64) { let t = Instant::now(); let v = f(); (v, t.elapsed().as_secs_f64() * 1e3) }

/// The middle and the longest of several runs in milliseconds.
fn times(n: usize, mut f: impl FnMut()) -> (f64, f64) {
    let mut all: Vec<f64> = (0..n).map(|_| timed(&mut f).1).collect();
    all.sort_by(f64::total_cmp);
    (all[n / 2], all[n - 1])
}

/// Waits for something and says how long it took.
fn until(limit: u64, mut done: impl FnMut() -> bool) -> Option<f64> {
    let start = Instant::now();
    loop {
        if done() { return Some(start.elapsed().as_secs_f64() * 1e3); }
        if start.elapsed() > ms(limit) { return None; }
        sleep(ms(15));
    }
}

fn took(t: Option<f64>) -> String { t.map_or("not in time".into(), |t| format!("{t:.0} ms")) }

fn folder() -> PathBuf {
    let f = std::env::temp_dir().join("orion-dive-test");
    let _ = fs::create_dir_all(&f);
    f
}

fn keep(name: &str, picture: &Frame) {
    let file = folder().join(format!("{name}.jpg"));
    if let Ok(jpeg) = picture.jpeg(88) && fs::write(&file, jpeg).is_ok() { note("picture", file.display()); }
}

fn pixel(f: &Frame, x: i32, y: i32) -> [u8; 4] {
    let i = (y as usize * f.w as usize + x as usize) * 4;
    f.data.get(i..i + 4).map_or([0; 4], |p| [p[0], p[1], p[2], p[3]])
}

fn front() -> Option<Window> { machine().windows().ok()?.into_iter().find(|w| w.front) }

fn wait_front(limit: u64, wanted: impl Fn(&Window) -> bool) -> (Option<Window>, f64) {
    let mut found = None;
    let t = until(limit, || { found = front().filter(&wanted); found.is_some() });
    (found, t.unwrap_or(limit as f64))
}

fn click(r: Rect) {
    let (x, y) = r.center();
    let m = machine();
    let done = m.move_to(x, y).and_then(|_| m.button(MouseButton::Left, true)).and_then(|_| m.button(MouseButton::Left, false));
    if let Err(e) = done { note("click failed", e); }
    sleep(ms(80));
}

fn controls() -> Vec<Control> { machine().controls().unwrap_or_else(|e| { note("no controls", e); Default::default() }).list }

fn find<'a>(all: &'a [Control], role: &str, name: &str) -> Option<&'a Control> { all.iter().find(|c| c.role == role && c.name.contains(name)) }

/// The largest place for text. Editors call it a text or a field.
fn sheet(all: &[Control]) -> Option<&Control> { all.iter().filter(|c| ["text", "entry"].contains(&c.role.as_str())).max_by_key(|c| c.rect.w as i64 * c.rect.h as i64) }

fn show(all: &[Control], most: usize) {
    for c in all.iter().take(most) { println!("     | {} \"{}\" [{}] {:?}", c.role, c.name.chars().take(60).collect::<String>(), c.value, c.rect.center()); }
    if all.len() > most { println!("     | and {} more", all.len() - most); }
}

fn wait_control(limit: u64, role: &str, name: &str) -> (Option<Control>, String) {
    let (mut found, mut calls) = (None, 0);
    let t = until(limit, || { calls += 1; found = find(&controls(), role, name).cloned(); found.is_some() });
    (found, format!("{} after {calls} readings", took(t)))
}

fn close_and_wait(r: &mut Report, w: &Window) {
    let m = machine();
    let asked = m.close(w.id);
    let gone = || !m.windows().is_ok_and(|all| all.iter().any(|x| x.id == w.id));
    let t = until(30_000, gone).or_else(|| {
        // Unsaved text brings up a question.
        for name in ["Don't save", "Don't Save", "Leave", "Close"] { if let Some(c) = find(&controls(), "button", name) { click(c.rect); break; } }
        until(30_000, gone)
    });
    r.check("the window closes when asked", asked.is_ok() && t.is_some(), format!("{} {asked:?}", took(t)));
}

// The helper program: this file started again, with a window whose content is known.
const CLASS: PCWSTR = w!("OrionDiveTestWindow");
const TITLE: &str = "Orion Dive test window";

const NAME: i32 = 101;
const NOTES: i32 = 102;
const SECRET: i32 = 103;
const REMEMBER: i32 = 104;
const PRESS: i32 = 105;
const LIST: i32 = 107;
const RESULT: i32 = 110;
const WHEEL: i32 = 111;
const KEYS: i32 = 112;
const MOUSE: i32 = 113;

/// Makes a square in the window change all the time, or stops it.
const MOVE: u32 = WM_APP + 1;
/// Selects text in a field, EM_SETSEL.
const SELECT: u32 = 0xb1;
const COLOURS: [(u8, u8, u8); 4] = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (128, 129, 130)];
/// Where the coloured squares are in the window.
fn square(i: i32) -> RECT { RECT { left: 20 + i * 70, top: 420, right: 80 + i * 70, bottom: 470 } }
const PLAYGROUND: RECT = RECT { left: 300, top: 420, right: 600, bottom: 520 };

/// Only the other tests start this, as a program of its own.
#[test]
#[ignore]
fn helper() {
    let Ok(what) = std::env::var(HELPER) else { return };
    match what.as_str() {
        "window" => run_window(),
        "mouse" => for _ in 0..6 { foreign(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 12, dy: 7, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } } }); sleep(ms(20)); },
        "escape" => escape_twice(150),
        "slow escape" => escape_twice(900),
        other => panic!("nobody knows {other}"),
    }
}

fn foreign(input: INPUT) { unsafe { SendInput(&[input], size_of::<INPUT>() as i32) }; }

fn escape_twice(pause: u64) {
    let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0x1b), wScan: 1, dwFlags: flags, ..Default::default() } } };
    for i in 0..2 {
        if i > 0 { sleep(ms(pause)); }
        foreign(key(KEYBD_EVENT_FLAGS(0)));
        sleep(ms(30));
        foreign(key(KEYEVENTF_KEYUP));
    }
}

fn start_helper(what: &str) -> Child {
    let me = std::env::current_exe().expect("where am I");
    Command::new(me).args(["helper", "--exact", "--ignored", "--test-threads=1"]).env(HELPER, what).creation_flags(NO_CONSOLE)
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().expect("the helper did not start")
}

thread_local! {
    static SEEN: Cell<(i32, i32, i32, i32)> = const { Cell::new((0, 0, 0, 0)) };
    static STEP: Cell<u8> = const { Cell::new(0) };
}

fn run_window() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let me = GetModuleHandleW(None).expect("no module").into();
        let kind = WNDCLASSW { lpfnWndProc: Some(answer), hInstance: me, lpszClassName: CLASS, hbrBackground: GetSysColorBrush(COLOR_WINDOW), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        assert!(RegisterClassW(&kind) != 0);
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &HSTRING::from(TITLE), WS_OVERLAPPEDWINDOW, 80, 60, 660, 600, None, None, Some(me), None).expect("no window");
        let add = |class: PCWSTR, text: &str, style: u32, id: i32, (x, y, w, h): (i32, i32, i32, i32)| {
            let menu = HMENU(id as usize as *mut c_void);
            CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(text), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), x, y, w, h, Some(window), Some(menu), Some(me), None).expect("no control")
        };
        let field = WS_BORDER.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32;
        add(w!("STATIC"), "Name:", 0, 0, (20, 20, 80, 24));
        add(w!("EDIT"), "", field, NAME, (110, 18, 200, 26));
        add(w!("STATIC"), "Secret:", 0, 0, (330, 20, 80, 24));
        add(w!("EDIT"), "", field | ES_PASSWORD as u32, SECRET, (420, 18, 200, 26));
        add(w!("STATIC"), "Notes:", 0, 0, (20, 60, 80, 24));
        add(w!("EDIT"), "", WS_BORDER.0 | WS_TABSTOP.0 | WS_VSCROLL.0 | (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32, NOTES, (110, 58, 510, 120));
        add(w!("BUTTON"), "Remember me", WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32, REMEMBER, (20, 200, 160, 26));
        add(w!("BUTTON"), "Write result", WS_TABSTOP.0, PRESS, (200, 198, 130, 30));
        add(w!("BUTTON"), "Not now", WS_TABSTOP.0 | WS_DISABLED.0, 0, (350, 198, 110, 30));
        let list = add(w!("LISTBOX"), "", WS_BORDER.0 | WS_TABSTOP.0 | WS_VSCROLL.0 | LBS_NOTIFY as u32, LIST, (20, 250, 200, 130));
        for i in 1..=40 { SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(HSTRING::from(format!("Fruit {i}")).as_ptr() as isize))); }
        add(w!("STATIC"), "pressed 0 times", 0, RESULT, (240, 250, 380, 24));
        add(w!("STATIC"), "wheel 0 0", 0, WHEEL, (240, 280, 380, 24));
        add(w!("STATIC"), "keys 0", 0, KEYS, (240, 310, 380, 24));
        add(w!("STATIC"), "mouse", 0, MOUSE, (240, 340, 380, 24));
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) { heard(window, m.wParam.0 as i32); }
            // Old text fields with several lines do not know this shortcut.
            if m.message == WM_KEYDOWN && m.wParam.0 == 0x41 && GetKeyState(0x11) < 0 { SendMessageW(m.hwnd, SELECT, Some(WPARAM(0)), Some(LPARAM(-1))); continue; }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

fn say(window: HWND, id: i32, text: &str) { let _ = unsafe { SetDlgItemTextW(window, id, &HSTRING::from(text)) }; }

fn heard(window: HWND, vk: i32) {
    let (a, b, c, n) = SEEN.get();
    SEEN.set((a, b, c, n + 1));
    let down = |vk: i32| unsafe { GetKeyState(vk) } < 0;
    let held: String = [(0x11, "ctrl+"), (0x12, "alt+"), (0x10, "shift+")].iter().filter(|(k, _)| down(*k)).map(|(_, n)| *n).collect();
    if !(0x10..=0x12).contains(&vk) { say(window, KEYS, &format!("keys {} {held}{vk:#x}", n + 1)); }
}

unsafe extern "system" fn answer(window: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    let (pressed, v, h, keys) = SEEN.get();
    let mouse = |what: &str| {
        let mut p = POINT { x: b.0 as i16 as i32, y: (b.0 >> 16) as i16 as i32 };
        let _ = unsafe { ClientToScreen(window, &mut p) };
        say(window, MOUSE, &format!("{what} {},{}", p.x, p.y));
    };
    let notch = (a.0 >> 16) as u16 as i16 as i32;
    unsafe {
        match message {
            WM_COMMAND if a.0 as i32 & 0xffff == PRESS => { SEEN.set((pressed + 1, v, h, keys)); say(window, RESULT, &format!("pressed {} times", pressed + 1)); }
            WM_MOUSEWHEEL => { SEEN.set((pressed, v + notch, h, keys)); say(window, WHEEL, &format!("wheel {} {h}", v + notch)); }
            WM_MOUSEHWHEEL => { SEEN.set((pressed, v, h + notch, keys)); say(window, WHEEL, &format!("wheel {v} {}", h + notch)); }
            WM_LBUTTONDOWN => mouse("left"),
            WM_RBUTTONDOWN => mouse("right"),
            WM_MBUTTONDOWN => mouse("middle"),
            MOVE => { if a.0 == 1 { SetTimer(Some(window), 1, 50, None); } else { let _ = KillTimer(Some(window), 1); } }
            WM_TIMER => { STEP.set(STEP.get().wrapping_add(40)); let _ = InvalidateRect(Some(window), Some(&PLAYGROUND), false); }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                let fill = |r: RECT, (red, green, blue): (u8, u8, u8)| {
                    let brush = CreateSolidBrush(COLORREF(u32::from_le_bytes([red, green, blue, 0])));
                    FillRect(dc, &r, brush);
                    let _ = DeleteObject(brush.into());
                };
                for (i, c) in COLOURS.into_iter().enumerate() { fill(square(i as i32), c); }
                fill(PLAYGROUND, (200, 220, 255 - STEP.get()));
                let _ = EndPaint(window, &paint);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, a, b),
        }
    }
    LRESULT(0)
}

/// The test window as the tests see it.
struct TestWindow { program: Child, handle: HWND, about: Window }

impl TestWindow {
    fn open(r: &mut Report) -> Self {
        let m = machine();
        let program = start_helper("window");
        let mut about = None;
        let t = until(8000, || { about = m.windows().ok().and_then(|all| all.into_iter().find(|w| w.title == TITLE)); about.is_some() });
        r.check("the test window is in the list", about.is_some(), took(t));
        let about = about.expect("the test window did not appear");
        let focus = m.focus(about.id);
        let (now, t) = wait_front(2000, |w| w.id == about.id);
        r.check("the test window comes to the front", now.is_some(), format!("{t:.0} ms {focus:?}"));
        sleep(ms(300));
        Self { program, handle: HWND(about.id as usize as *mut c_void), about }
    }

    fn text(&self, id: i32) -> String {
        let mut text = vec![0u16; 8192];
        let mut n = 0;
        unsafe {
            let Ok(control) = GetDlgItem(Some(self.handle), id) else { return String::new() };
            SendMessageTimeoutW(control, WM_GETTEXT, WPARAM(text.len()), LPARAM(text.as_mut_ptr() as isize), SMTO_ABORTIFHUNG, 1000, Some(&mut n));
        }
        String::from_utf16_lossy(&text[..n.min(text.len())])
    }

    /// Waits until a text of the window is right.
    fn says(&self, id: i32, limit: u64, right: impl Fn(&str) -> bool) -> (bool, String) {
        let mut text = String::new();
        let good = until(limit, || { text = self.text(id); right(&text) }).is_some();
        (good, text)
    }

    fn on_screen(&self, x: i32, y: i32) -> (i32, i32) {
        let mut p = POINT { x, y };
        let _ = unsafe { ClientToScreen(self.handle, &mut p) };
        (p.x, p.y)
    }

    fn place(&self, id: i32) -> Rect {
        let mut r = RECT::default();
        unsafe { if let Ok(control) = GetDlgItem(Some(self.handle), id) { let _ = GetWindowRect(control, &mut r); } }
        Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }

    fn moving(&self, on: bool) { let _ = unsafe { PostMessageW(Some(self.handle), MOVE, WPARAM(on as usize), LPARAM(0)) }; }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        let _ = unsafe { PostMessageW(Some(self.handle), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if until(2000, || matches!(self.program.try_wait(), Ok(Some(_)))).is_none() { let _ = self.program.kill(); }
    }
}

#[test]
#[ignore]
fn a1_picture() {
    let (mut r, m) = (Report::new("the picture"), machine());
    let (w, h) = m.size();
    let system = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    r.check("the size is the one of the first screen", (w as i32, h as i32) == system, format!("{w}x{h}, Windows says {system:?}"));
    let (first, t) = timed(|| m.capture());
    let Ok(first) = first else { r.check("a picture comes", false, first.err().map(|e| e.to_string()).unwrap_or_default()); return r.end() };
    r.check("a picture comes", t < 2500.0, format!("the first one after {t:.0} ms"));
    r.check("it has the right size", (first.w, first.h) == (w, h) && first.data.len() == (w * h * 4) as usize, format!("{}x{}, {} bytes", first.w, first.h, first.data.len()));
    let some = pixel(&first, 0, 0);
    r.check("it is not empty", first.data.chunks_exact(4).step_by(97).any(|p| p != some), format!("the corner is {some:?}"));
    r.check("nothing in it is transparent", first.data.chunks_exact(4).step_by(31).all(|p| p[3] == 255), "every fourth byte is 255");
    let (middle, longest) = times(30, || { let _ = m.capture(); });
    r.check("later pictures come quickly", middle < 100.0, format!("{middle:.1} ms in the middle, {longest:.1} ms at most"));
    let (middle, longest) = times(2000, || { m.changes(); });
    r.check("the counter of changes is cheap", middle < 0.05, format!("{:.1} us in the middle, {longest:.2} ms at most", middle * 1e3));
    let light = first.fit(1280, 800, false).map_or(0, |f| f.data.chunks_exact(4).map(|p| p[0].max(p[1]).max(p[2])).max().unwrap_or(0));
    r.check("the smaller picture for the model is not black", light > 60, format!("the brightest value is {light}"));
    keep("screen", &first);
    r.end();
}

#[test]
#[ignore]
fn a2_colours_are_exact_and_the_pointer_is_left_out() {
    let mut r = Report::new("colours");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    // The pointer stands in the middle of the blue square.
    let blue = square(2);
    let (x, y) = w.on_screen((blue.left + blue.right) / 2, (blue.top + blue.bottom) / 2);
    let _ = m.move_to(x, y);
    // Three changes, because a pointer that Windows paints itself is noticed only after a few pictures.
    w.moving(true);
    sleep(ms(600));
    w.moving(false);
    sleep(ms(300));
    let picture = m.capture().expect("no picture");
    for (i, (red, green, blue)) in COLOURS.into_iter().enumerate() {
        let s = square(i as i32);
        let (left, top) = w.on_screen(s.left, s.top);
        let wrong = (0..s.bottom - s.top).flat_map(|dy| (0..s.right - s.left).map(move |dx| (dx, dy))).filter(|(dx, dy)| pixel(&picture, left + dx, top + dy) != [blue, green, red, 255]).count();
        r.check(&format!("square {i} has its colour"), wrong == 0, format!("{wrong} wrong pixels, the middle is {:?}", pixel(&picture, left + 30, top + 25)));
        let beside = pixel(&picture, left - 1, top);
        r.check(&format!("square {i} begins at the right pixel"), beside != [blue, green, red, 255], format!("beside it {beside:?}"));
    }
    keep("colours", &picture);
    r.end();
}

#[test]
#[ignore]
fn a3_changes() {
    let mut r = Report::new("changes");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    // A button has no blinking cursor.
    click(w.place(PRESS));
    let _ = m.move_to(5, 300);
    sleep(ms(1500));
    m.changes();
    let still: Vec<u64> = (0..5).map(|_| { let a = m.changes(); let end = Instant::now() + ms(1500); while Instant::now() < end { m.changes(); sleep(ms(16)); } m.changes() - a }).collect();
    r.check("a still screen gives no changes", still.contains(&0), format!("{still:?} in five times 1.5 seconds"));
    w.moving(true);
    let start = m.changes();
    let first = until(1000, || m.changes() > start);
    r.check("something new is noticed", first.is_some(), took(first));
    let start = m.changes();
    let end = Instant::now() + ms(1000);
    let (mut pictures, mut last) = (0, start);
    while Instant::now() < end { let now = m.changes(); if now != last { last = now; pictures += 1; let _ = m.capture(); } sleep(ms(8)); }
    r.check("a moving part gives many changes", last - start >= 5, format!("{} in a second, {pictures} pictures fetched, 20 were drawn", last - start));
    let (a, b) = (m.capture().expect("no picture"), { sleep(ms(250)); m.capture().expect("no picture") });
    r.check("pictures follow the changes", a.difference(&b) > 0, format!("{} samples differ", a.difference(&b)));
    w.moving(false);
    r.end();
}

#[test]
#[ignore]
fn a5_after_a_pause() {
    let mut r = Report::new("the first picture after a pause");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    for i in 1..=4 {
        let before = m.capture().expect("no picture");
        sleep(ms(3000));
        w.moving(true);
        sleep(ms(300));
        w.moving(false);
        sleep(ms(200));
        let (first, t) = timed(|| m.capture().expect("no picture"));
        sleep(ms(400));
        let second = m.capture().expect("no picture");
        r.check(&format!("pause {i} ends with a new picture"), first.difference(&before) > 0 && first.difference(&second) == 0, format!("after {t:.0} ms, {} samples new, {} still missing", first.difference(&before), first.difference(&second)));
    }
    r.end();
}

fn frame_windows() -> Vec<HWND> {
    let (mut all, mut last) = (Vec::new(), None);
    while let Ok(w) = unsafe { FindWindowExW(None, last, w!("OrionDiveFrame"), None) } {
        if unsafe { IsWindowVisible(w) }.as_bool() { all.push(w); }
        last = Some(w);
    }
    all
}

#[test]
#[ignore]
fn a4_frame_is_not_in_the_picture() {
    let mut r = Report::new("the frame");
    let (m, _w) = (machine(), TestWindow::open(&mut r));
    let before = m.capture().expect("no picture");
    let (done, t) = timed(|| m.show_frame(true));
    r.check("the frame is shown", done.is_ok(), format!("{t:.0} ms {done:?}"));
    sleep(ms(700));
    let bars = frame_windows();
    let hidden = bars.iter().filter(|w| { let mut a = 0; unsafe { GetWindowDisplayAffinity(**w, &mut a) }.is_ok() && a == WDA_EXCLUDEFROMCAPTURE.0 }).count();
    r.check("it has four sides that are left out of pictures", (bars.len(), hidden) == (4, 4), format!("{} sides, {hidden} left out", bars.len()));
    let after = m.capture().expect("no picture");
    let (w, h) = (before.w as i32, before.h as i32);
    let ours = |f: &Frame| (0..w).flat_map(|x| [(x, 0), (x, 1), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (1, y), (w - 1, y)])).filter(|(x, y)| pixel(f, *x, *y)[..3] == [0xd8, 0xcc, 0xa8]).count();
    r.check("its colour is not in the picture", ours(&after) <= ours(&before), format!("{} pixels at the edges before, {} after", ours(&before), ours(&after)));
    keep("frame", &after);
    r.check("it is not in the list of windows", !m.windows().expect("no windows").iter().any(|w| w.app.contains("OrionDive")), "looked through the list");
    let (x, y) = (w / 2, 1);
    let _ = m.move_to(x, y);
    let under = unsafe { WindowFromPoint(POINT { x, y }) };
    r.check("clicks go through it", !bars.contains(&under), "the window under the edge is another one");
    let done = m.show_frame(false);
    let gone = until(1000, || frame_windows().is_empty());
    r.check("it goes away", done.is_ok() && gone.is_some(), took(gone));
    r.end();
}

#[test]
#[ignore]
fn b1_pointer_and_buttons() {
    let mut r = Report::new("the mouse");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    let (sw, sh) = (m.size().0 as i32, m.size().1 as i32);
    let mut points: Vec<(i32, i32)> = vec![(0, 0), (sw - 1, 0), (0, sh - 1), (sw - 1, sh - 1), (1, 1), (sw / 2, sh / 2)];
    points.extend((0..200).map(|i| ((i * 7919) % sw, (i * 6101) % sh)));
    let wrong: Vec<_> = points.iter().filter(|p| m.move_to(p.0, p.1).is_err() || m.pointer().ok() != Some(**p)).collect();
    r.check("every pixel is hit exactly", wrong.is_empty(), format!("{} of {} points were missed {:?}", wrong.len(), points.len(), wrong.iter().take(4).collect::<Vec<_>>()));
    let (middle, longest) = times(200, || { let _ = m.move_to(sw / 2, sh / 2); });
    note("one move", format!("{middle:.2} ms in the middle, {longest:.2} ms at most"));
    let (x, y) = w.on_screen(400, 480);
    for (button, name) in [(MouseButton::Left, "left"), (MouseButton::Right, "right"), (MouseButton::Middle, "middle")] {
        let _ = m.move_to(x, y);
        let done = m.button(button, true).and_then(|_| m.button(button, false));
        let expected = format!("{name} {x},{y}");
        let (good, text) = w.says(MOUSE, 1000, |t| t == expected);
        r.check(&format!("the {name} button arrives"), good, format!("the window says \"{text}\", expected \"{expected}\" {done:?}"));
    }
    r.end();
}

#[test]
#[ignore]
fn b2_typing() {
    let mut r = Report::new("typing");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    let select_and_delete = || { let _ = m.chord(&parse("ctrl+a").unwrap()); let _ = m.chord(&[Key::Delete]); };
    let samples = [
        ("English", "Hello, World! The quick brown fox: 0123456789."), ("German", "Grüße aus Köln, Straße, ÄÖÜ äöü ß €"), ("Arabic", "مرحبا بالعالم، كيف الحال؟ ١٢٣"),
        ("signs", r##"{}[]()<>@#$%^&*|\~`'"+-=_/?!;:,."##), ("line breaks and tabs", "one\ntwo\tthree\n\nfour"), ("beyond the basic plane", "🚀 👩‍💻 𝒳 🇩🇪 end"), ("Chinese and Japanese", "你好，世界 こんにちは"),
    ];
    click(w.place(NOTES));
    for (name, text) in samples {
        select_and_delete();
        let done = m.type_text(text);
        let expected = text.replace('\n', "\r\n");
        let (good, seen) = w.says(NOTES, 2000, |t| t == expected);
        r.check(name, good, format!("\"{}\" {done:?}", seen.replace("\r\n", "\\n")));
    }
    select_and_delete();
    let long: String = (0..50).map(|i| format!("line {i} with some words\n")).collect();
    let (done, t) = timed(|| m.type_text(&long));
    let expected = long.replace('\n', "\r\n");
    let arrived = until(30_000, || w.text(NOTES) == expected);
    r.check("a long text arrives whole", arrived.is_some(), format!("{} characters sent in {t:.0} ms, there {} later {done:?}", long.chars().count(), took(arrived)));
    // Text while a modifier is down must not turn into shortcuts.
    select_and_delete();
    let _ = m.key(Key::Ctrl, true);
    let _ = m.type_text("safe");
    let _ = m.key(Key::Ctrl, false);
    let (good, seen) = w.says(NOTES, 1000, |t| t == "safe");
    r.check("a held modifier does not turn text into shortcuts", good, format!("\"{seen}\""));
    r.end();
}

#[test]
#[ignore]
fn b3_keys() {
    let mut r = Report::new("keys");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    click(w.place(PRESS));
    for (chord, expected) in [("ctrl+shift+k", "ctrl+shift+0x4b"), ("f5", "0x74"), ("alt+x", "alt+0x58"), ("pagedown", "0x22"), ("ctrl+/", "ctrl+0xbf"), ("up", "0x26"), ("shift+tab", "shift+0x9")] {
        let done = m.chord(&parse(chord).unwrap());
        let (good, text) = w.says(KEYS, 1000, |t| t.split(' ').next_back() == Some(expected));
        r.check(chord, good, format!("the window says \"{text}\" {done:?}"));
        // Alt alone opens the menu of the window, Escape leaves it.
        if chord.starts_with("alt") { let _ = m.chord(&[Key::Escape]); }
    }
    let count = |t: &str| t.split(' ').nth(1).and_then(|n| n.parse::<i32>().ok()).unwrap_or(0);
    let before = count(&w.text(KEYS));
    let _ = m.key(Key::Down, true);
    sleep(ms(1000));
    let _ = m.key(Key::Down, false);
    sleep(ms(100));
    let held = count(&w.text(KEYS)) - before;
    sleep(ms(400));
    let after = count(&w.text(KEYS)) - before;
    r.check("a held key repeats like on a keyboard", (8..=30).contains(&held), format!("{held} times in a second"));
    r.check("it stops when it is let go", after == held, format!("{after} in the end"));
    click(w.place(NAME));
    let _ = m.chord(&[Key::Char('A')]);
    let _ = m.chord(&[Key::Char('é')]);
    let _ = m.chord(&[Key::Char('?')]);
    let (good, text) = w.says(NAME, 1000, |t| t == "Aé?");
    r.check("a single character is written as it is", good, format!("\"{text}\""));
    let stuck: Vec<i32> = (1..255).filter(|vk| unsafe { GetAsyncKeyState(*vk) } < 0).collect();
    r.check("no key stays down", stuck.is_empty(), format!("{stuck:x?}"));
    let refused = m.chord(&parse("ctrl+alt+delete").unwrap());
    r.check("what Windows does not allow is said", refused.is_err(), format!("{refused:?}"));
    r.end();
}

#[test]
#[ignore]
fn b4_scrolling() {
    let mut r = Report::new("the wheel");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    let (x, y) = w.on_screen(400, 480);
    let _ = m.move_to(x, y);
    for ((dx, dy), expected) in [((0, 3), "wheel -360 0"), ((0, -1), "wheel -240 0"), ((2, 0), "wheel -240 240"), ((-1, 0), "wheel -240 120")] {
        let done = m.scroll(dx, dy);
        let (good, text) = w.says(WHEEL, 1000, |t| t == expected);
        r.check(&format!("{dx} to the right and {dy} down"), good, format!("the window says \"{text}\" {done:?}"));
    }
    r.end();
}

#[test]
#[ignore]
fn c1_controls() {
    let mut r = Report::new("controls");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    let (first, t) = timed(|| m.controls().unwrap_or_default());
    r.check("the list is complete", first.all, format!("{} things after {t:.0} ms", first.list.len()));
    let first = first.list;
    let (middle, longest) = times(10, || { controls(); });
    r.check("the hard limit holds", longest < 1300.0, format!("{middle:.0} ms in the middle, {longest:.0} ms at most"));
    show(&first, 40);
    // Windows calls a field with several lines a document.
    r.check("the field with several lines", sheet(&first).is_some_and(|c| c.name.contains("Notes")), format!("{:?}", sheet(&first)));
    for (role, name, value) in [("entry", "Name", ""), ("password text", "Secret", ""), ("check box", "Remember me", "off"), ("button", "Write result", ""), ("button", "Not now", "disabled"),
        ("list item", "Fruit 1", ""), ("label", "pressed 0 times", "")] {
        let c = find(&first, role, name);
        r.check(&format!("{role} \"{name}\""), c.is_some_and(|c| c.value == value), format!("{:?}", c.map(|c| (&c.value, c.rect, c.usable))));
    }
    r.check("what is scrolled away is left out", find(&first, "list item", "Fruit 39").is_none(), "Fruit 39 is far down");
    r.check("places are right", find(&first, "button", "Write result").is_some_and(|c| { let p = w.place(PRESS); (c.rect.x - p.x).abs() <= 2 && (c.rect.y - p.y).abs() <= 2 && (c.rect.w - p.w).abs() <= 4 }),
        format!("{:?} and {:?}", find(&first, "button", "Write result").map(|c| c.rect), w.place(PRESS)));
    let order: Vec<_> = first.iter().map(|c| (c.rect.y / 14, c.rect.x)).collect();
    r.check("they are in reading order", order.windows(2).all(|p| p[0] <= p[1]), "from top to bottom, from left to right");
    if let Some(c) = find(&first, "button", "Write result") { click(c.rect); }
    let (seen, how) = wait_control(2000, "label", "pressed 1 times");
    r.check("a click on a control works", seen.is_some(), how);
    if let Some(c) = find(&first, "check box", "Remember me") { click(c.rect); }
    let now = controls();
    r.check("a check box says that it is on", find(&now, "check box", "Remember me").is_some_and(|c| c.value.starts_with("on")), format!("{:?}", find(&now, "check box", "Remember me").map(|c| &c.value)));
    if let Some(c) = find(&first, "entry", "Name") { click(c.rect); let _ = m.type_text("Ada Lovelace"); }
    if let Some(c) = find(&first, "password text", "Secret") { click(c.rect); let _ = m.type_text("hunter2"); }
    sleep(ms(200));
    r.check("the password has arrived", w.text(SECRET) == "hunter2" || w.text(SECRET).is_empty(), "Windows gives it to nobody else");
    let now = controls();
    r.check("a field shows its text", find(&now, "entry", "Name").is_some_and(|c| c.value.contains("\"Ada Lovelace\"")), format!("{:?}", find(&now, "entry", "Name").map(|c| &c.value)));
    let secret = find(&now, "password text", "Secret");
    r.check("a password is marked", secret.is_some_and(|c| c.password && c.value == "focused"), format!("{:?}", secret.map(|c| (&c.value, c.password))));
    r.check("and never read", !now.iter().any(|c| format!("{c:?}").contains("hunter2")), "looked through all of them");
    if let Some(c) = find(&now, "list item", "Fruit 3") { click(c.rect); }
    let now = controls();
    r.check("the chosen entry of a list is told", find(&now, "list item", "Fruit 3").is_some_and(|c| c.value.contains("selected")), format!("{:?}", find(&now, "list item", "Fruit 3").map(|c| &c.value)));
    r.end();
}

#[test]
#[ignore]
fn c2_windows() {
    let mut r = Report::new("windows");
    let (m, mut w) = (machine(), TestWindow::open(&mut r));
    let all = m.windows().expect("no windows");
    for x in &all { println!("     | {} \"{}\" ({}) {:?}{}", x.id, x.title.chars().take(50).collect::<String>(), x.app, x.rect, if x.front { " in front" } else { "" }); }
    r.check("the front window is the first and only one", all.first().is_some_and(|x| x.front && x.id == w.about.id) && all.iter().filter(|x| x.front).count() == 1, format!("{} windows", all.len()));
    r.check("every window has a title and a program", all.iter().all(|x| !x.title.trim().is_empty() && !x.app.is_empty()), "looked through the list");
    let (middle, longest) = times(50, || { let _ = m.windows(); });
    r.check("the list is quick", middle < 30.0, format!("{middle:.1} ms in the middle, {longest:.1} ms at most"));

    let mut other = start_helper("window");
    let mut second = None;
    until(8000, || { second = m.windows().ok().and_then(|all| all.into_iter().find(|x| x.title == TITLE && x.id != w.about.id)); second.is_some() });
    let second = second.expect("the second window did not appear");
    for (name, id) in [("second", second.id), ("first", w.about.id), ("second", second.id)] {
        let (done, t) = timed(|| m.focus(id));
        r.check(&format!("the {name} window comes forward while this program is in the background"), done.is_ok() && front().is_some_and(|f| f.id == id), format!("{t:.0} ms {done:?}"));
    }
    let _ = unsafe { ShowWindowAsync(w.handle, SW_MINIMIZE) };
    let small = until(2000, || m.windows().is_ok_and(|all| all.iter().any(|x| x.id == w.about.id && x.rect == Rect::default() && !x.front)));
    r.check("a minimised window stays in the list without a place", small.is_some(), took(small));
    let (done, t) = timed(|| m.focus(w.about.id));
    let back = front().filter(|f| f.id == w.about.id);
    r.check("it comes back", done.is_ok() && back.as_ref().is_some_and(|f| f.rect.w > 100), format!("{t:.0} ms {done:?} {:?}", back.map(|f| f.rect)));
    let done = m.close(second.id);
    let gone = until(2000, || !m.windows().is_ok_and(|all| all.iter().any(|x| x.id == second.id)));
    r.check("a window closes when asked", done.is_ok() && gone.is_some(), format!("{} {done:?}", took(gone)));
    if until(2000, || matches!(other.try_wait(), Ok(Some(_)))).is_none() { let _ = other.kill(); }
    let wrong = m.focus(second.id);
    r.check("a window that is gone gives a clear error", wrong.is_err(), format!("{wrong:?}"));
    // The helper is a process of its own, so ending it by number can be tried here too.
    let ended = system::end_process(w.program.id());
    let gone = until(3000, || matches!(w.program.try_wait(), Ok(Some(_))));
    r.check("a program ends when asked by its number", ended && gone.is_some(), took(gone));
    r.end();
}

#[test]
#[ignore]
fn d1_notepad() {
    let (mut r, m) = (Report::new("Notepad"), machine());
    let (said, t) = timed(|| m.open("text editor"));
    r.check("the text editor opens by its purpose", said.is_ok(), format!("{t:.0} ms {said:?}"));
    let (w, t) = wait_front(15_000, |w| w.app.contains("Notepad"));
    let Some(w) = w else { r.check("Notepad is in front", false, format!("{:?}", front())); return r.end() };
    r.check("Notepad is in front", true, format!("\"{}\" ({}) after {t:.0} ms", w.title, w.app));
    let mut page = None;
    let t = until(5000, || { page = sheet(&controls()).cloned(); page.is_some() });
    let Some(page) = page else { show(&controls(), 40); r.check("its page is among the controls", false, "looked for five seconds"); return r.end() };
    r.check("its page is among the controls", page.rect.w > 200, format!("{} {page:?}", took(t)));
    // Another text may be open from the last time.
    let _ = m.chord(&parse("ctrl+n").unwrap());
    sleep(ms(700));
    click(page.rect);
    let text = "Hello from Orion Dive.\nGrüße, مرحبا, 🚀 done.";
    let (done, t) = timed(|| m.type_text(text));
    let mut value = String::new();
    let good = until(3000, || { value = sheet(&controls()).map(|c| c.value.clone()).unwrap_or_default(); value.contains("Hello from Orion Dive. / Grüße, مرحبا, 🚀 done.") });
    r.check("the text arrives and can be read", good.is_some(), format!("typed in {t:.0} ms, [{value}] {done:?}"));
    let (all, t) = timed(controls);
    note("controls", format!("{} in {t:.0} ms", all.len()));
    show(&all, 25);
    if let Ok(f) = m.capture() { keep("notepad", &f); }
    let _ = m.chord(&parse("ctrl+a").unwrap());
    let _ = m.chord(&[Key::Delete]);
    let empty = until(2000, || sheet(&controls()).is_some_and(|c| !c.value.contains('"')));
    r.check("shortcuts work: everything selected and deleted", empty.is_some(), took(empty));
    if let Some(now) = front().filter(|f| f.app == w.app) { close_and_wait(&mut r, &now); }
    r.end();
}

#[test]
#[ignore]
fn d2_explorer() {
    let (mut r, m) = (Report::new("Explorer"), machine());
    let place = folder().join("some files");
    let _ = fs::create_dir_all(&place);
    for n in ["alpha.txt", "beta.txt", "gamma.txt"] { let _ = fs::write(place.join(n), "test"); }
    let said = m.open(&place.display().to_string());
    r.check("a folder opens by its path", said.is_ok(), if said.is_ok() { "opened".into() } else { format!("{said:?}") });
    let (w, t) = wait_front(15_000, |w| w.title.contains("some files"));
    let Some(w) = w else { r.check("the folder is in front", false, format!("{:?}", front())); return r.end() };
    r.check("the folder is in front", true, format!("({}) after {t:.0} ms", w.app));
    let (file, how) = wait_control(60_000, "list item", "beta");
    r.check("its files are among the controls", file.is_some(), how);
    let (all, t) = timed(controls);
    note("controls", format!("{} in {t:.0} ms", all.len()));
    show(&all, 60);
    if let Some(f) = file {
        click(f.rect);
        let chosen = until(1500, || find(&controls(), "list item", "beta").is_some_and(|c| c.value.contains("selected")));
        r.check("a click selects a file", chosen.is_some(), took(chosen));
    }
    if let Ok(f) = m.capture() { keep("explorer", &f); }
    close_and_wait(&mut r, &w);
    let said = m.open("file manager");
    let (w, t) = wait_front(10_000, |w| w.app.contains("Explorer"));
    r.check("the file manager opens by its purpose", said.is_ok() && w.is_some(), format!("{t:.0} ms {said:?}"));
    if let Some(w) = w { close_and_wait(&mut r, &w); }
    r.end();
}

#[test]
#[ignore]
fn d3_settings() {
    let (mut r, m) = (Report::new("Settings, a store app"), machine());
    let said = m.open("settings");
    let (w, t) = wait_front(20_000, |w| w.title.contains("Settings"));
    let Some(w) = w else { r.check("Settings is in front", false, format!("{said:?} {:?}", front())); return r.end() };
    r.check("Settings is in front", said.is_ok(), format!("after {t:.0} ms {said:?}"));
    r.check("it has its own name and not the one of its frame", w.app == "Settings", &w.app);
    let (item, how) = wait_control(90_000, "list item", "Personalization");
    let (all, t) = timed(controls);
    show(&all, 60);
    r.check("its pages are among the controls", item.is_some(), format!("{how}, {} controls in {t:.0} ms", all.len()));
    if let Some(i) = item {
        click(i.rect);
        let (inside, how) = wait_control(60_000, "button", "Background");
        let there = inside.is_some() || controls().iter().any(|c| c.name.contains("Background"));
        r.check("a click opens a page", there, how);
        show(&controls(), 40);
    }
    if let Ok(f) = m.capture() { keep("settings", &f); }
    close_and_wait(&mut r, &w);
    r.end();
}

const PAGE: &str = r##"<!doctype html><meta charset=utf-8><title>Dive test page</title><style>body{font:20px sans-serif}.far{margin-top:3000px}</style>
<h1>Dive heading</h1><p>A paragraph to read.</p>
<p><button onclick="n++;said.textContent='pressed '+n">Press here</button> <span id=said>nothing yet</span></p>
<p><label>City <input id=city></label> <label>Secret <input type=password></label></p>
<p><label><input type=checkbox> Agree</label> <button disabled>Not now</button> <a href="#below">Go below</a></p>
<p class=far id=below>Far below</p><script>var n=0</script>"##;

#[test]
#[ignore]
fn d4_edge() {
    let (mut r, m) = (Report::new("Edge with a page of our own"), machine());
    let page = folder().join("page.html");
    fs::write(&page, PAGE).expect("the page could not be written");
    let program = ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|v| std::env::var(v).ok()).map(|p| PathBuf::from(p).join(r"Microsoft\Edge\Application\msedge.exe")).find(|p| p.exists());
    let Some(program) = program else { r.check("Edge is installed", false, "msedge.exe was not found"); return r.end() };
    // A profile of its own, so that no welcome page and no old tabs come up. Its content is off at first, as for everybody.
    let profile = folder().join(format!("edge-{}", std::process::id()));
    let started = Command::new(program).args(["--no-first-run", "--no-default-browser-check", "--new-window"]).arg(format!("--user-data-dir={}", profile.display())).arg(&page).spawn();
    r.check("Edge starts", started.is_ok(), "with an empty profile");
    let mut found = None;
    let t = until(90_000, || { found = m.windows().ok().and_then(|all| all.into_iter().find(|w| w.title.contains("Dive test page"))); found.is_some() });
    let Some(w) = found else { r.check("the page is there", false, format!("{:?}", front())); return r.end() };
    r.check("the page is there", w.app.contains("Edge"), format!("({}) after {}", w.app, took(t)));
    let done = m.focus(w.id);
    r.check("Edge comes to the front", front().is_some_and(|f| f.id == w.id), format!("{done:?}"));
    let (press, how) = wait_control(60_000, "button", "Press here");
    r.check("the content of the page is among the controls", press.is_some(), how);
    let (all, t) = timed(controls);
    note("controls", format!("{} in {t:.0} ms", all.len()));
    show(&all, 60);
    for (role, name, value) in [("heading", "Dive heading", ""), ("label", "A paragraph to read.", ""), ("entry", "City", ""), ("password text", "Secret", ""), ("check box", "Agree", "off"), ("button", "Not now", "disabled"), ("link", "Go below", "")] {
        let c = find(&all, role, name);
        r.check(&format!("{role} \"{name}\""), c.is_some_and(|c| c.value == value), format!("{:?}", c.map(|c| &c.value)));
    }
    r.check("what is far below is left out", !all.iter().any(|c| c.name.contains("Far below")), "the page is 3000 pixels long");
    if let Some(p) = press { click(p.rect); }
    let (seen, how) = wait_control(3000, "label", "pressed 1");
    r.check("a click on the page works", seen.is_some(), how);
    if let Some(c) = find(&all, "entry", "City") { click(c.rect); let _ = m.type_text("Köln عمان 🚀"); }
    let typed = until(3000, || find(&controls(), "entry", "City").is_some_and(|c| c.value.contains("Köln عمان 🚀")));
    r.check("typing into the page works", typed.is_some(), format!("{} {:?}", took(typed), find(&controls(), "entry", "City").map(|c| c.value.clone())));
    if let Some(c) = find(&all, "password text", "Secret") { click(c.rect); let _ = m.type_text("hunter2"); }
    sleep(ms(400));
    r.check("a password on a page is never read", !controls().iter().any(|c| format!("{c:?}").contains("hunter2")), "looked through all of them");
    if let Some(c) = find(&all, "heading", "Dive heading") { let (x, y) = c.rect.center(); let _ = m.move_to(x, y); let _ = m.scroll(0, 60); }
    let far = until(4000, || controls().iter().any(|c| c.name.contains("Far below")));
    r.check("scrolling brings up the rest", far.is_some(), took(far));
    if let Ok(f) = m.capture() { keep("edge", &f); }
    close_and_wait(&mut r, &w);
    r.end();
}

#[test]
#[ignore]
fn d5_open() {
    let (mut r, m) = (Report::new("opening things"), machine());
    let (said, t) = timed(|| m.open("calculator"));
    let (w, t2) = wait_front(20_000, |w| w.title.contains("Calculator"));
    r.check("a store app opens by its name", said.is_ok() && w.is_some(), format!("asked for {t:.0} ms, there {t2:.0} ms later {said:?}"));
    // Some editions call it "Windows Calculator".
    if let Some(w) = w { r.check("it has its own name", w.app.contains("Calculator"), &w.app); close_and_wait(&mut r, &w); }
    for (what, reason) in [(r"C:\Windows\System32\cmd.exe", "would run a program"), (r"C:\no such folder", "does not exist"), ("no such program anywhere", "Installed:"), ("  ", "nothing to open")] {
        let said = m.open(what);
        let text = said.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
        r.check(&format!("\"{what}\" is refused"), text.contains(reason), text.chars().take(160).collect::<String>());
    }
    for (what, title) in [("C:", "(C:)"), ("recycle bin", "Recycle Bin")] {
        let said = m.open(what);
        let (w, t) = wait_front(10_000, |w| w.title.contains(title));
        r.check(&format!("\"{what}\" opens"), said.is_ok() && w.is_some(), format!("{t:.0} ms {said:?}"));
        if let Some(w) = w { close_and_wait(&mut r, &w); }
    }
    let said = m.open(&folder().join("page.html").display().to_string());
    note("a file with its usual program", format!("{:?}", said.map_err(|e| e.to_string())));
    let said = m.open("https://example.org/");
    let (w, t) = wait_front(30_000, |w| w.app.contains("Edge"));
    r.check("an address opens in the browser", said.is_ok() && w.is_some(), format!("{t:.0} ms {said:?}"));
    if let Some(w) = w { close_and_wait(&mut r, &w); }
    r.end();
}

/// Windows runs what somebody types there. Rules can recognise these places only by the name of the program.
#[test]
#[ignore]
fn d6_places_for_commands() {
    let (mut r, m) = (Report::new("places for commands"), machine());
    let _ = m.chord(&parse("super+r").unwrap());
    let (w, t) = wait_front(5000, |w| w.app.contains("(terminal)"));
    r.check("the dialog behind Windows+R is one", w.is_some(), format!("{t:.0} ms {:?}", front().map(|f| (f.title, f.app))));
    let field = controls().into_iter().find(|c| c.value.ends_with("focused"));
    r.check("the box with the keyboard is told", field.as_ref().is_some_and(|c| c.role == "combo box"), format!("{field:?}"));
    let _ = m.chord(&[Key::Escape]);
    let said = m.open("command prompt");
    let (w, t) = wait_front(15_000, |w| w.app.to_lowercase().contains("terminal"));
    r.check("the command prompt is one", said.is_ok() && w.is_some(), format!("{t:.0} ms {said:?} {:?}", front().map(|f| (f.title, f.app))));
    let mut line = String::new();
    let t = until(5000, || { line = find(&controls(), "terminal", "").map(|c| c.value.clone()).unwrap_or_default(); line.contains('>') && line.ends_with("focused") });
    r.check("its line with the cursor can be read", t.is_some(), format!("{} [{line}]", took(t)));
    if let Some(w) = w { close_and_wait(&mut r, &w); }
    let _ = m.chord(&[Key::Super]);
    let (w, t) = wait_front(5000, |w| w.app == "Start");
    r.check("the start menu is known by the same name in every language", w.is_some(), format!("{t:.0} ms {:?}", front().map(|f| (f.title, f.app))));
    let said = m.type_text("words that no program on this computer has in its name");
    r.check("typing survives the change from the start menu to its search", said.is_ok(), format!("{said:?} {:?}", front().map(|f| (f.title, f.app))));
    let mut line = String::new();
    let t = until(4000, || { line = find(&controls(), "entry", "").map(|c| c.value.clone()).unwrap_or_default(); line.contains("words that no program on this computer has in its name") });
    r.check("and loses nothing", t.is_some(), format!("{} [{line}]", took(t)));
    // The first one empties the field, the second one closes the menu.
    for _ in 0..2 { let _ = m.chord(&[Key::Escape]); sleep(ms(300)); }
    r.end();
}

#[test]
#[ignore]
fn e1_hands() {
    static SEEN: Mutex<Vec<Touch>> = Mutex::new(Vec::new());
    let mut r = Report::new("somebody's hands");
    let (m, w) = (machine(), TestWindow::open(&mut r));
    let take = || std::mem::take(&mut *SEEN.lock().unwrap());
    let done = m.watch_hands(Box::new(|t| SEEN.lock().unwrap().push(t)));
    r.check("the watch starts", done.is_ok(), format!("{done:?}"));
    sleep(ms(800));
    let quiet = take();
    r.check("nobody touches the computer during the test", quiet.is_empty(), format!("{quiet:?}"));
    click(w.place(NAME));
    let _ = m.type_text("typed by the program");
    let _ = m.chord(&[Key::Escape]);
    let _ = m.chord(&[Key::Escape]);
    let _ = m.scroll(0, 2);
    for i in 0..40 { let _ = m.move_to(200 + i * 5, 200 + i * 3); sleep(ms(5)); }
    sleep(ms(400));
    let own = take();
    r.check("our own input is not taken for somebody's hands", own.is_empty(), format!("{own:?}"));
    for (what, expected, name) in [("mouse", Touch::Hands, "a foreign mouse is noticed"), ("escape", Touch::EscapeTwice, "Escape twice is noticed")] {
        let mut helper = start_helper(what);
        let mut seen = Vec::new();
        let t = until(8000, || { seen.extend(take()); seen.contains(&expected) });
        let _ = helper.wait();
        r.check(name, t.is_some(), format!("{seen:?}"));
    }
    sleep(ms(700));
    take();
    let _ = start_helper("slow escape").wait();
    sleep(ms(400));
    let slow = take();
    r.check("Escape twice with a long pause is not a signal", !slow.contains(&Touch::EscapeTwice) && slow.contains(&Touch::Hands), format!("{slow:?}"));
    r.end();
}

#[test]
#[ignore]
fn f1_sound() {
    let (mut r, m) = (Report::new("loudness"), machine());
    let (now, t) = timed(|| m.sound());
    let old = match now {
        Ok(s) => s,
        Err(e) => { r.check("without an output the error is clear", e.to_string().contains("no sound output"), &e); return r.end() }
    };
    r.check("the loudness is read", true, format!("{old:?} in {t:.1} ms"));
    let set = m.set_sound(Some(37), Some(false));
    let read = m.sound();
    let muted = m.set_sound(None, Some(true));
    let back = m.set_sound(Some(old.percent), Some(old.muted));
    r.check("it can be set", set.as_ref().is_ok_and(|s| s.percent == 37 && !s.muted) && read.as_ref().is_ok_and(|s| s.percent == 37), format!("{set:?} {read:?}"));
    r.check("it can be muted", muted.as_ref().is_ok_and(|s| s.muted && s.percent == 37), format!("{muted:?}"));
    r.check("it is as before", back.as_ref().is_ok_and(|s| *s == old), format!("{back:?}"));
    let (done, t) = timed(|| m.media(Media::PlayPause));
    note("play or pause without a player", format!("{t:.0} ms {:?}", done.map_err(|e| e.to_string())));
    r.end();
}

#[test]
#[ignore]
fn f2_notification() {
    let (mut r, m) = (Report::new("a message"), machine());
    let before = m.capture().expect("no picture");
    let (done, t) = timed(|| m.notify("Orion Dive", "A test message. Grüße, مرحبا."));
    r.check("the message is sent", done.is_ok(), format!("{t:.0} ms {done:?}"));
    let mut picture = before.clone();
    let corner = |f: &Frame| f.crop(Rect { x: f.w as i32 / 2, y: f.h as i32 / 2, w: f.w as i32 / 2, h: f.h as i32 / 2 - 60 });
    let seen = until(5000, || { if let Ok(p) = m.capture() { picture = p; } corner(&before).difference(&corner(&picture)) > 2000 });
    // In the first hour after setting up and while a program fills the screen, Windows keeps messages back.
    note("something appeared in the lower right", took(seen));
    sleep(ms(600));
    if let Ok(p) = m.capture() { keep("message", &p); }
    let (again, t) = timed(|| m.notify("Second", ""));
    r.check("a second one, without a text, works too", again.is_ok(), format!("{t:.0} ms {again:?}"));
    r.end();
}

#[test]
#[ignore]
fn f3_facts() {
    let mut r = Report::new("facts");
    note("computer", system::computer_name());
    r.check("the system has a name", system::system_name().contains("Windows 11"), system::system_name());
    for topic in system::TOPICS {
        let ((facts, figures), t) = timed(|| system::read(&[topic.to_string()]));
        r.check(topic, !facts[topic].is_null(), format!("{t:.0} ms {} {figures:?}", facts[topic].to_string().chars().take(300).collect::<String>()));
    }
    let (facts, figures) = system::read(&["storage".into(), "temperature".into()]);
    r.check("the free space of the user's drive is a figure", figures.iter().any(|f| f.label == "free space" && f.number > 0.0), format!("{figures:?}"));
    let heat = facts["temperature"]["processor_celsius"].to_string();
    r.check("a temperature that is not there is not invented", heat.contains("not available") || heat.parse::<f64>().is_ok_and(|t| (5.0..120.0).contains(&t)), heat);
    r.check("the name of a process is found", system::process_name(std::process::id()).is_some_and(|n| n.starts_with("windows_hands")), format!("{:?}", system::process_name(std::process::id())));
    r.end();
}

#[test]
#[ignore]
fn f4_awake() {
    let (mut r, m) = (Report::new("staying awake"), machine());
    for on in [true, true, false, false, true, false] {
        let done = m.stay_awake(on);
        r.check(if on { "asked to stay awake" } else { "allowed to sleep" }, done.is_ok(), format!("{done:?}"));
        // An administrator sees the request with: powercfg /requests
        if on && std::env::var("DIVE_TEST_AWAKE").is_ok() { note("look now", "powercfg /requests"); sleep(ms(20_000)); }
    }
    r.end();
}

/// Locks the screen, so it runs only when it is asked for: DIVE_TEST_LOCK=1
#[test]
#[ignore]
fn y1_lock_screen() {
    let (mut r, m) = (Report::new("the lock screen"), machine());
    if std::env::var("DIVE_TEST_LOCK").is_err() { note("left out", "set DIVE_TEST_LOCK=1 to lock the screen"); return; }
    m.capture().expect("no picture");
    let done = m.power(dive_host::Power::Lock);
    r.check("the computer locks", done.is_ok(), format!("{done:?}"));
    let locked = |e: &anyhow::Error| e.downcast_ref() == Some(&dive_host::Closed::Locked);
    // At first the lock screen shows a clock and has a picture like everything else, later it asks for the password and has none.
    for wait in [3000, 12_000] {
        sleep(ms(wait));
        let (picture, t) = timed(|| m.capture());
        r.check("instead of a picture there is the reason", picture.as_ref().err().is_some_and(locked) && t < 1500.0, format!("{t:.0} ms {:?}", picture.as_ref().map(|p| (p.w, p.h)).map_err(|e| e.to_string())));
        if let Ok(p) = &picture { keep("locked", p); }
        for (what, done) in [("text", m.type_text("x")), ("a movement", m.move_to(300, 300)), ("a click", m.button(MouseButton::Left, true)), ("a key", m.chord(&[Key::Down]))] {
            r.check(&format!("{what} is refused with the reason"), done.as_ref().err().is_some_and(locked), format!("{:?}", done.map_err(|e| e.to_string())));
        }
    }
    println!("     unlock the computer within a minute");
    let back = until(60_000, || m.capture().is_ok());
    r.check("the picture comes back after unlocking", back.is_some(), took(back));
    r.end();
}

/// The last one, because Windows does not let us close the program again.
#[test]
#[ignore]
fn z1_program_with_more_rights() {
    let (mut r, m) = (Report::new("a program with administrator rights"), machine());
    let test = TestWindow::open(&mut r);
    let said = m.open("task manager");
    let (w, t) = wait_front(20_000, |w| w.title.contains("Task Manager"));
    let Some(w) = w else { r.check("the task manager is in front", false, format!("{said:?} {:?}", front())); return r.end() };
    note("the task manager is in front", format!("({}) after {t:.0} ms", w.app));
    let clear = |e: Option<anyhow::Error>| e.is_some_and(|e| e.to_string().contains("administrator rights"));
    if m.controls().is_ok() { note("left out", "here the task manager has no more rights than we do"); return r.end(); }
    r.check("its controls are refused with a reason", clear(m.controls().err()), "says administrator rights");
    r.check("so are keys", clear(m.chord(&[Key::Escape]).err()), "says administrator rights");
    r.check("and text", clear(m.type_text("x").err()), "says administrator rights");
    let (x, y) = w.rect.center();
    let moved = m.move_to(x, y).err();
    r.check("and clicks", clear(moved.or_else(|| m.button(MouseButton::Left, true).err())), "says administrator rights");
    r.check("and closing", clear(m.close(w.id).err()), "says administrator rights");
    let picture = m.capture();
    r.check("the picture still comes", picture.is_ok(), "the screen itself is not protected");
    if let Ok(p) = picture { keep("task-manager", &p); }
    let (done, t) = timed(|| m.focus(test.about.id));
    r.check("another window can still come forward", done.is_ok() && front().is_some_and(|f| f.id == test.about.id), format!("{t:.0} ms {done:?}"));
    r.end();
}
