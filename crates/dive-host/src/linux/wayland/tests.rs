//! Eyes and hands on real desktops. Each test starts one of its own that has no screen, so nobody sees it and no other one is touched.
//! They need labwc or sway, dbus-daemon and wlr-randr, and those that use programs also these programs. What is missing is skipped with a word.
//!
//! cargo test -p dive-host --lib wayland -- --nocapture
//!
//! DIVE_DESKTOPS names other desktops than labwc and sway, for example a script that starts the one of Raspberry Pi OS with its own settings.

use std::{
    fs, os::unix::fs::PermissionsExt, path::PathBuf, process::{Child, Command, Stdio}, sync::{Mutex, MutexGuard}, thread::sleep, time::{Duration, Instant},
};

use super::*;
use crate::linux::{TURN, lock};

fn ms(n: u64) -> Duration { Duration::from_millis(n) }

/// Waits for something and says how long it took.
pub fn until(limit: u64, mut done: impl FnMut() -> bool) -> Option<f64> {
    let start = Instant::now();
    loop {
        if done() { return Some(start.elapsed().as_secs_f64() * 1e3); }
        if start.elapsed() > ms(limit) { return None; }
        sleep(ms(5));
    }
}

/// The middle and the longest of several runs in milliseconds.
fn times(n: usize, mut f: impl FnMut()) -> String {
    let mut all: Vec<f64> = (0..n).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1e3 }).collect();
    all.sort_by(f64::total_cmp);
    format!("{:.2} ms at best, {:.2} ms in the middle, {:.2} ms at most", all[0], all[n / 2], all[n - 1])
}

fn has(program: &str) -> bool { std::path::Path::new(program).is_absolute() && std::path::Path::new(program).exists() || std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|p| p.join(program).is_file()) }

/// A desktop of its own in a folder of its own. The programs of this process find it through their environment, so there is only one at a time.
struct Desk { kind: &'static str, folder: PathBuf, children: Vec<Child>, _turn: MutexGuard<'static, ()> }

impl Desk {
    /// `how` goes to wlr-randr, for example "--custom-mode 800x480 --transform 90".
    fn start(kind: &'static str, how: &str) -> Option<Self> {
        let desk = Self::with_screens(kind, 1)?;
        desk.output(how);
        Some(desk)
    }

    fn with_screens(kind: &'static str, screens: u8) -> Option<Self> {
        let turn = lock(&TURN);
        if let Some(p) = [kind, "dbus-daemon", "wlr-randr"].iter().find(|p| !has(p)) { println!("skipped, there is no {p}"); return None; }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        let folder = std::env::temp_dir().join(format!("orion-dive-desk-{}-{now}", std::process::id()));
        fs::create_dir_all(folder.join("config/labwc")).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        let home = folder.display().to_string();
        // SAFETY: only one of these tests runs at a time, and nothing else in this process reads or writes the environment meanwhile.
        unsafe {
            for (name, value) in [("XDG_RUNTIME_DIR", home.clone()), ("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={home}/bus")), ("XDG_CONFIG_HOME", format!("{home}/config")),
                ("XDG_DATA_HOME", format!("{home}/data")), ("XDG_CACHE_HOME", format!("{home}/cache")), ("GSETTINGS_BACKEND", "memory".into())] { std::env::set_var(name, value); }
            for name in ["WAYLAND_DISPLAY", "DISPLAY", "SWAYSOCK"] { std::env::remove_var(name); }
        }
        let mut desk = Self { kind, folder, children: Vec::new(), _turn: turn };
        desk.run(Command::new("dbus-daemon").args(["--session", "--nofork", "--nopidfile", &format!("--address=unix:path={home}/bus")]));
        // The desktop tells its own children where the X server is, and what else they have to know.
        let tell = format!("env > {home}/env.new && mv {home}/env.new {home}/env");
        let mut c = Command::new(kind);
        if kind.ends_with("sway") {
            fs::write(desk.file("sway"), format!("xwayland enable\nexec sh -c '{tell}'\n")).unwrap();
            c.arg("-c").arg(desk.file("sway"));
        } else { c.args(["-s", &format!("sh -c '{tell}'")]); }
        desk.run(c.env("WLR_BACKENDS", "headless").env("WLR_HEADLESS_OUTPUTS", screens.to_string()).env("WLR_LIBINPUT_NO_DEVICES", "1").env("WLR_RENDERER", "pixman"));
        until(8000, || desk.file("env").exists()).unwrap_or_else(|| panic!("{kind} does not start"));
        for line in fs::read_to_string(desk.file("env")).unwrap().lines() {
            if let Some((name, value)) = line.split_once('=') && ["WAYLAND_DISPLAY", "DISPLAY", "SWAYSOCK"].contains(&name) { unsafe { std::env::set_var(name, value) } }
        }
        Some(desk)
    }

    fn output(&self, how: &str) { self.outputs(&format!("--output HEADLESS-1 {how}")); }

    fn outputs(&self, how: &str) {
        let done = Command::new("wlr-randr").args(how.split_whitespace()).output().unwrap();
        assert!(done.status.success(), "wlr-randr {how}: {}", String::from_utf8_lossy(&done.stderr));
    }

    fn run(&mut self, c: &mut Command) -> u32 {
        let show = std::env::var_os("DIVE_SHOW").is_some();
        let child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(if show { Stdio::inherit() } else { Stdio::null() }).spawn().unwrap_or_else(|e| panic!("{c:?}: {e}"));
        self.children.push(child);
        self.children.last().unwrap().id()
    }

    /// Starts a program and waits until its window is in front.
    fn open(&mut self, m: &dyn Machine, line: &str) -> Option<Window> {
        let program = line.split_whitespace().find(|w| *w != "env" && !w.contains('='))?;
        if !has(program) { println!("skipped, there is no {program}"); return None; }
        let before: Vec<u64> = m.windows().unwrap().iter().map(|w| w.id).collect();
        self.run(Command::new("sh").args(["-c", &format!("exec {line}")]).current_dir(&self.folder));
        let mut found = None;
        until(20_000, || { found = m.windows().unwrap().into_iter().find(|w| w.front && !before.contains(&w.id)); found.is_some() })
            .unwrap_or_else(|| panic!("{line} shows no window on {}", self.kind));
        found
    }

    /// Ends the desktop, but not the programs in it.
    fn end(&mut self) { let c = &mut self.children[1]; let _ = c.kill(); let _ = c.wait(); }

    fn file(&self, name: &str) -> PathBuf { self.folder.join(name) }

    fn read(&self, name: &str) -> String { String::from_utf8_lossy(&fs::read(self.file(name)).unwrap_or_default()).trim_end_matches('\n').into() }

    /// Leaves a picture for somebody who wants to look at it.
    fn keep(&self, name: &str, f: &Frame) {
        let folder = std::env::temp_dir().join("orion-dive-test");
        let _ = fs::create_dir_all(&folder);
        if let Ok(jpeg) = f.jpeg(90) { let _ = fs::write(folder.join(format!("{}-{name}.jpg", self.kind.rsplit('/').next().unwrap())), jpeg); }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        for c in self.children.iter_mut().rev() { let _ = c.kill(); let _ = c.wait(); }
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn pixel(f: &Frame, x: i32, y: i32) -> [u8; 3] { let i = (y as usize * f.w as usize + x as usize) * 4; [f.data[i], f.data[i + 1], f.data[i + 2]] }

fn chord(m: &dyn Machine, keys: &str) { m.chord(&crate::keys::parse(keys).unwrap()).unwrap(); }

fn desktops() -> Vec<&'static str> { std::env::var("DIVE_DESKTOPS").map_or("labwc sway", |v| v.leak()).split_whitespace().collect() }
const HANDHELD: &str = "--custom-mode 800x480";
const TEXT: &str = "Hello, World! 100% {ok} <a@b.c> ~`|\\ مرحباً يا عالم، كيف الحال؟ Grüße, où ça? 🚀🎉 你好 Привет";

/// Programs of every kind that take a text, and the keys that end it. They leave it in the file "paper".
const WRITERS: [(&str, &str); 7] = [
    ("mousepad --disable-server paper", "ctrl+s"),
    ("zenity --entry > paper", "enter"),
    ("featherpad --standalone paper", "ctrl+s"),
    ("foot sh -c 'cat > paper'", "enter"),
    ("env GDK_BACKEND=x11 mousepad --disable-server paper", "ctrl+s"),
    ("env QT_QPA_PLATFORM=xcb featherpad --standalone paper", "ctrl+s"),
    ("xterm -u8 -e sh -c 'cat > paper'", "enter"),
];

#[test]
fn the_right_desktop_is_chosen() {
    for kind in desktops() {
        let Some(desk) = Desk::start(kind, HANDHELD) else { continue };
        let m = crate::this_machine().unwrap();
        assert_eq!(m.size(), (800, 480), "{kind}");
        drop((m, desk));
        // Nothing is left of the desktop but its name.
        assert!(crate::this_machine().is_err());
    }
}

#[test]
fn no_letter_is_lost_in_any_program() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        let m = crate::this_machine().unwrap();
        for (line, end) in WRITERS {
            fs::write(desk.file("paper"), "").unwrap();
            // The window has only just come to the front. That is when letters are lost.
            let Some(w) = desk.open(&*m, line) else { continue };
            let start = Instant::now();
            m.type_text(TEXT).unwrap();
            let typed = start.elapsed();
            chord(&*m, end);
            let read = until(4000, || desk.read("paper") == TEXT);
            if read.is_none() { desk.keep("letters", &m.capture().unwrap()); }
            println!("{kind}, {line}: {} letters in {typed:.0?}", TEXT.chars().count());
            assert_eq!(desk.read("paper"), TEXT, "{kind}, {line}");
            // Some are gone already after their last key.
            let _ = m.close(w.id);
            until(5000, || m.windows().unwrap().iter().all(|o| o.id != w.id)).unwrap_or_else(|| panic!("{line} does not close"));
        }
    }
}

/// What another program sees of the screen, with the pointer or without it. Desktops that draw the pointer themselves show it in both.
fn grim(pointer: bool) -> Frame { grim_with(if pointer { &["-c"] } else { &[] }) }

fn grim_with(more: &[&str]) -> Frame {
    let raw = Command::new("grim").args(more).args(["-t", "ppm", "-"]).output().unwrap().stdout;
    let mut head = raw.splitn(4, |b| *b == b'\n');
    let mut line = || String::from_utf8_lossy(head.next().unwrap_or_default()).into_owned();
    let (kind, size) = (line(), line());
    line();
    let (w, h) = size.split_once(' ').unwrap_or_else(|| panic!("{kind}"));
    Frame { w: w.parse().unwrap(), h: h.parse().unwrap(), data: head.next().unwrap().as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [*b, *g, *r, 0]).collect() }
}

/// Points that are clearly different, in parts of a thousand.
fn different(a: &Frame, b: &Frame) -> usize {
    if (a.w, a.h) != (b.w, b.h) { return 1000; }
    a.data.chunks_exact(4).zip(b.data.chunks_exact(4)).filter(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 2)).count() * 1000 / (a.w * a.h) as usize
}

/// Waits until nothing moves on the screen any more.
fn still(m: &dyn Machine) {
    let (mut last, mut since) = (m.changes(), Instant::now());
    until(8000, || { let n = m.changes(); if n != last { (last, since) = (n, Instant::now()); } since.elapsed() > ms(400) }).expect("something keeps moving");
}

const COLOURS: &str = "foot -F -o pad=0x0 sh -c 'for i in $(seq 40); do printf \"\\033[4%dm %d colours of the line \\033[0m\\n\" $((i % 8)) $i; done; sleep 1000'";
const TURNS: [&str; 8] = ["normal", "90", "180", "270", "flipped", "flipped-90", "flipped-180", "flipped-270"];

#[test]
fn pictures_are_those_that_people_see() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        if !has("grim") { return println!("skipped, there is no grim"); }
        let m = crate::this_machine().unwrap();
        if desk.open(&*m, COLOURS).is_none() { return; }
        m.move_to(300, 200).unwrap();
        for turn in TURNS {
            for scale in [1, 2] {
                desk.output(&format!("--transform {turn} --scale {scale}"));
                sleep(ms(300));
                still(&*m);
                let (ours, theirs) = (m.capture().unwrap(), grim(false));
                let wanted = if turn.contains("90") || turn.contains("270") { (480, 800) } else { (800, 480) };
                assert_eq!((ours.w, ours.h), wanted, "{kind} {turn} {scale}");
                assert_eq!(m.size(), wanted);
                let off = different(&ours, &theirs);
                if off > 0 { desk.keep("ours", &ours); desk.keep("theirs", &theirs); }
                assert_eq!(off, 0, "{kind} {turn} {scale}");
            }
        }
        println!("{kind}: the same as grim in all {} positions, plain and at twice the size", TURNS.len());
    }
}

/// A program that fills the screen and writes down where the pointer is and what is pressed there, in real pixels.
const MOUSE: &str = "foot -F -o pad=0x0 -o scrollback.multiplier=1 sh -c 'stty raw -echo; printf \"\\033[?1003h\\033[?1016h\"; cat > mouse'";

/// The reports so far: button or wheel, x, y, and whether it went down.
fn reports(desk: &Desk) -> Vec<(i32, i32, i32, bool)> {
    desk.read("mouse").split("\x1b[<").filter_map(|r| {
        let down = r.trim_end().ends_with('M');
        let n: Vec<i32> = r.trim_end_matches(['M', 'm', '\n']).split(';').filter_map(|n| n.parse().ok()).collect();
        (n.len() == 3).then(|| (n[0], n[1], n[2], down))
    }).collect()
}

/// Where the picture changes, the upper left corner of it.
fn corner(a: &Frame, b: &Frame, near: (i32, i32)) -> Option<(i32, i32)> {
    let spots: Vec<(i32, i32)> = (0..a.h as i32).flat_map(|y| (0..a.w as i32).map(move |x| (x, y)))
        .filter(|(x, y)| x.abs_diff(near.0) < 40 && y.abs_diff(near.1) < 40 && pixel(a, *x, *y) != pixel(b, *x, *y)).collect();
    Some((spots.iter().map(|s| s.0).min()?, spots.iter().map(|s| s.1).min()?))
}

#[test]
fn the_pointer_goes_exactly_where_it_is_sent() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        if !has("grim") { return println!("skipped, there is no grim"); }
        let m = crate::this_machine().unwrap();
        if desk.open(&*m, MOUSE).is_none() { return; }
        // The window is there a moment before the program in it listens.
        let mut i = 0;
        until(4000, || { i += 1; m.move_to(200 + i % 2, 100).unwrap(); sleep(ms(20)); !reports(&desk).is_empty() }).expect("no pointer arrives");
        for (turn, scale) in TURNS.iter().map(|t| (*t, 1.0)).chain([("normal", 2.0), ("90", 2.0), ("normal", 1.5), ("270", 1.25)]) {
            desk.output(&format!("--transform {turn} --scale {scale}"));
            sleep(ms(300));
            still(&*m);
            let (w, h) = (m.size().0 as i32, m.size().1 as i32);
            // The program leaves a narrow edge free that is always the same.
            let (mut edge, mut before, mut most) = (None, grim(true), 0);
            for (x, y) in [(w / 2, h / 2), (30, 40), (w - 30, h - 40), (123, 77), (w - 40, 61), (47, h - 90)] {
                let since = reports(&desk).len();
                m.move_to(x, y).unwrap();
                assert_eq!(m.pointer().unwrap(), (x, y));
                until(2000, || reports(&desk).len() > since).unwrap_or_else(|| panic!("{kind} {turn} {scale}: nothing arrives at {x}, {y}"));
                let last = *reports(&desk).last().unwrap();
                let off = (last.1 - x, last.2 - y);
                let first = *edge.get_or_insert(off);
                assert!(off.0.abs_diff(first.0) <= 1 && off.1.abs_diff(first.1) <= 1 && (-40..=1).contains(&off.0) && (-40..=1).contains(&off.1), "{kind} {turn} {scale}: {x}, {y} came out as {last:?}, before {first:?}");
                // The tip of the arrow, as people see it.
                still(&*m);
                let now = grim(true);
                let tip = corner(&before, &now, (x, y)).unwrap_or_else(|| panic!("{kind} {turn} {scale}: there is no pointer at {x}, {y}"));
                most = most.max(tip.0.abs_diff(x)).max(tip.1.abs_diff(y));
                before = now;
            }
            println!("{kind}, turned {turn}, scale {scale}: the tip is at most {most} points off");
            assert!(most as f64 <= 1.0 + scale, "{kind} {turn} {scale}");
        }
    }
}

#[test]
fn buttons_and_wheel_do_what_they_are_told() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        let m = crate::this_machine().unwrap();
        if desk.open(&*m, MOUSE).is_none() { return; }
        // The window is there a moment before the program in it listens.
        let mut i = 0;
        until(4000, || { i += 1; m.move_to(200 + i % 2, 100).unwrap(); sleep(ms(20)); !reports(&desk).is_empty() }).expect("no pointer arrives");
        still(&*m);
        let since = reports(&desk).len();
        for b in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] { m.button(b, true).unwrap(); m.button(b, false).unwrap(); }
        m.scroll(0, 2).unwrap();
        m.scroll(0, -1).unwrap();
        m.scroll(1, 0).unwrap();
        let wanted = [(0, true), (0, false), (1, true), (1, false), (2, true), (2, false), (65, true), (65, true), (64, true), (67, true)];
        // Thirty-five stands for a pointer that only moves, and nothing lets go of a wheel.
        let got = || reports(&desk).iter().skip(since).filter(|r| r.0 != 35 && (r.0 < 64 || r.3)).map(|r| (r.0, r.3)).collect::<Vec<_>>();
        until(2000, || got().len() >= wanted.len());
        assert_eq!(got(), wanted, "{kind}");
    }
}

#[test]
fn changes_are_noticed_and_stillness_too() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        let m = crate::this_machine().unwrap();
        if desk.open(&*m, "foot sh -c 'stty -echo; while read -r line; do printf \"%s\\n\" \"$line\"; done'").is_none() { return; }
        still(&*m);
        let n = m.changes();
        sleep(ms(1500));
        assert_eq!(m.changes(), n, "{kind}: something changes on a still screen");
        println!("{kind}, capture of a still screen: {}", times(40, || { m.capture().unwrap(); }));
        println!("{kind}, capture with 16 ms between: {}", times(40, || { m.capture().unwrap(); }));
        let mut delays: Vec<f64> = (0..20).map(|i| {
            let (before, n) = (m.capture().unwrap(), m.changes());
            sleep(ms(40 + i));
            let t = Instant::now();
            m.key(Key::Enter, true).unwrap();
            m.key(Key::Enter, false).unwrap();
            until(1000, || m.changes() != n).unwrap_or_else(|| panic!("{kind}: a new line goes unnoticed"));
            let seen = t.elapsed().as_secs_f64() * 1e3;
            until(1000, || different(&before, &m.capture().unwrap()) > 0 || before.data != m.capture().unwrap().data).unwrap_or_else(|| panic!("{kind}: the picture stays the old one"));
            seen
        }).collect();
        delays.sort_by(f64::total_cmp);
        println!("{kind}, from a key to the news of the change: {:.1} ms at best, {:.1} ms in the middle, {:.1} ms at most", delays[0], delays[10], delays[19]);
    }
}

#[test]
fn windows_are_listed_brought_to_the_front_and_closed() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        let m = crate::this_machine().unwrap();
        let mut ids = Vec::new();
        for name in ["first", "second", "third"] {
            let Some(w) = desk.open(&*m, &format!("foot -T {name} -a orion.{name} sh -c 'cat > {name}'")) else { return };
            assert_eq!((w.title.as_str(), w.app.as_str(), w.front), (name, format!("orion.{name}").as_str(), true), "{kind}");
            ids.push(w.id);
        }
        let names = || m.windows().unwrap().iter().map(|w| w.title.clone()).collect::<Vec<_>>();
        assert_eq!(names(), ["third", "second", "first"], "{kind}");
        for (i, name) in [(0, "first"), (2, "third"), (1, "second"), (0, "first")] {
            m.focus(ids[i]).unwrap();
            // Without a pause, as somebody who is in a hurry would do it.
            m.type_text(&format!("{name}!\n")).unwrap();
            until(2000, || desk.read(name).ends_with(&format!("{name}!"))).unwrap_or_else(|| panic!("{kind}: {name} holds {:?}", desk.read(name)));
            assert_eq!(names()[0], name, "{kind}");
        }
        assert_eq!((desk.read("first"), desk.read("second"), desk.read("third")), ("first!\nfirst!".into(), "second!".into(), "third!".into()), "{kind}");
        assert_eq!(names(), ["first", "second", "third"], "{kind}");
        m.close(ids[1]).unwrap();
        until(3000, || names() == ["first", "third"]).unwrap_or_else(|| panic!("{kind}: {:?}", names()));
        assert!(m.focus(ids[1]).is_err() && m.close(ids[1]).is_err());
    }
}

#[test]
fn the_frame_is_thin_and_in_nobodys_way() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        let m = crate::this_machine().unwrap();
        if desk.open(&*m, MOUSE).is_none() { return; }
        let (w, h) = (800, 480);
        let edges = [(1, 240), (w - 2, 240), (400, 1), (400, h - 2), (0, 0), (w - 1, h - 1)];
        let framed = |f: &Frame| edges.iter().filter(|(x, y)| pixel(f, *x, *y) == [0xd8, 0xcc, 0xa8]).count();
        assert_eq!(framed(&m.capture().unwrap()), 0);
        for _ in 0..2 {
            m.move_to(300, 300).unwrap();
            m.show_frame(true).unwrap();
            until(2000, || framed(&m.capture().unwrap()) == edges.len()).unwrap_or_else(|| panic!("{kind}: there is no frame"));
            let f = m.capture().unwrap();
            assert_ne!(pixel(&f, 4, 240), [0xd8, 0xcc, 0xa8], "{kind}: the frame is too thick");
            assert_eq!(m.windows().unwrap().len(), 1, "{kind}: the frame counts as a window");
            // A click on the frame reaches the window under it.
            let since = reports(&desk).len();
            m.move_to(1, 240).unwrap();
            m.button(MouseButton::Left, true).unwrap();
            m.button(MouseButton::Left, false).unwrap();
            until(2000, || reports(&desk).iter().skip(since).any(|r| r.0 == 0)).unwrap_or_else(|| panic!("{kind}: the frame catches the click"));
            m.show_frame(false).unwrap();
            until(2000, || framed(&m.capture().unwrap()) == 0).unwrap_or_else(|| panic!("{kind}: the frame stays"));
        }
    }
}

/// A strip along the upper edge that windows leave free, as the panels of most desktops do it.
fn panel(m: &Wayland, high: u32) -> impl Drop + use<> {
    use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
    use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{Anchor, ZwlrLayerSurfaceV1};
    struct Panel(ZwlrLayerSurfaceV1, wayland_client::protocol::wl_surface::WlSurface, Arc<Wire>, #[allow(dead_code)] screen::Sheet);
    impl Drop for Panel { fn drop(&mut self) { self.0.destroy(); self.1.destroy(); let _ = self.2.settle(); } }
    let (tools, qh) = (&m.wire.tools, &m.wire.qh);
    let surface = tools.compositor.create_surface(qh, ());
    let layer = tools.layers.as_ref().unwrap().get_layer_surface(&surface, None, Layer::Top, "panel".into(), qh, ());
    layer.set_size(0, high);
    layer.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
    layer.set_exclusive_zone(high as i32);
    surface.commit();
    m.wire.settle().unwrap();
    let layout = screen::Layout { format: wayland_client::protocol::wl_shm::Format::Xrgb8888, w: m.size().0, h: high, stride: m.size().0 * 4 };
    let sheet = screen::Sheet::new(&tools.shm, layout, qh).unwrap();
    surface.attach(Some(&sheet.buffer), 0, 0);
    surface.commit();
    m.wire.settle().unwrap();
    Panel(layer, surface, m.wire.clone(), sheet)
}

/// The menus of the front window, from the left to the right.
fn menus(m: &dyn Machine) -> Vec<crate::Control> {
    let mut all: Vec<_> = m.controls().unwrap().list.into_iter().filter(|c| matches!(c.role.as_str(), "menu" | "menu item") && !c.name.is_empty()).collect();
    let top = all.iter().map(|c| c.rect.y).min().unwrap_or(0);
    all.retain(|c| c.rect.y - top < 8);
    all.sort_by_key(|c| c.rect.x);
    all
}

/// Clicks into two opposite corners of every menu and looks which one opens. So the places are right to two points.
fn try_menus(m: &dyn Machine, what: &str) {
    until(5000, || menus(m).len() >= 4).unwrap_or_else(|| panic!("{what}: no menus but {:?}", m.controls().unwrap()));
    let all = menus(m);
    for (i, menu) in all.iter().enumerate() {
        let r = menu.rect;
        // The names of what is in the menu say which one it is.
        let mut inside = Vec::new();
        for (x, y) in [(r.x + 2, r.y + 2), (r.x + r.w - 3, r.y + r.h - 3)] {
            m.move_to(x, y).unwrap();
            m.button(MouseButton::Left, true).unwrap();
            m.button(MouseButton::Left, false).unwrap();
            let mut items = Vec::new();
            until(3000, || {
                items = m.controls().unwrap().list.into_iter().filter(|c| c.role.contains("menu") && c.rect.y > r.y + 8).map(|c| c.name).collect();
                items.len() >= 2
            }).unwrap_or_else(|| panic!("{what}: nothing opens at {x}, {y} in {menu:?}"));
            chord(m, "escape");
            until(3000, || menus(m).len() == all.len() && m.controls().unwrap().list.iter().all(|c| !c.role.contains("menu") || c.rect.y <= r.y + 8)).unwrap_or_else(|| panic!("{what}: {} does not close", menu.name));
            inside.push(items);
        }
        // A busy computer reads only a part of it in time.
        let within = |a: &[String], b: &[String]| a.iter().all(|n| b.contains(n));
        assert!(within(&inside[0], &inside[1]) || within(&inside[1], &inside[0]), "{what}: the corners of {} belong to different menus: {inside:?}", menu.name);
        assert!(all[..i].iter().all(|o| o.rect.x + o.rect.w <= r.x + 1), "{what}: menus lie above each other: {all:?}");
    }
}

#[test]
fn controls_lie_where_people_see_them() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        let m = Wayland::new().unwrap();
        for line in ["mousepad --disable-server", "env GDK_BACKEND=x11 mousepad --disable-server", "featherpad --standalone"] {
            let Some(w) = desk.open(&m, line) else { continue };
            try_menus(&m, &format!("{kind}, {line}"));
            let first = menus(&m)[0].rect;
            if !kind.ends_with("sway") {
                // By its title to another place. The same places after that would be the old ones.
                let title = (first.x + 60, first.y - 12);
                m.move_to(title.0, title.1).unwrap();
                m.button(MouseButton::Left, true).unwrap();
                // Only to the side, because it is as high as the screen, and an older desktop finds only what can be seen as a whole.
                for i in 1..=10 { m.move_to(title.0 + 6 * i, title.1).unwrap(); sleep(ms(10)); }
                m.button(MouseButton::Left, false).unwrap();
                let moved = until(3000, || menus(&m).first().is_some_and(|c| c.rect.x > first.x + 20));
                assert!(moved.is_some(), "{kind}, {line}: was at {first:?}, is at {:?}", menus(&m).first());
                try_menus(&m, &format!("{kind}, {line}, moved"));
            }
            let handle = windows::handle(&m.wire, w.id).unwrap();
            for high in [0, 36] {
                let strip = (high > 0).then(|| panel(&m, high));
                handle.set_maximized();
                m.wire.settle().unwrap();
                sleep(ms(300));
                try_menus(&m, &format!("{kind}, {line}, maximized under {high}"));
                handle.unset_maximized();
                m.wire.settle().unwrap();
                drop(strip);
            }
            m.close(w.id).unwrap();
            until(5000, || m.windows().unwrap().is_empty()).unwrap_or_else(|| panic!("{line} does not close"));
            println!("{kind}, {line}: every menu opens at both its corners");
        }
        // What this one says about places is wrong, so nothing of it may be told.
        if let Some(w) = desk.open(&m, "gnome-calculator") {
            sleep(ms(500));
            assert_eq!(m.controls().unwrap(), Vec::new().into());
            m.close(w.id).unwrap();
        }
    }
}

#[test]
fn a_locked_screen_is_told_and_nothing_is_typed_into_it() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        if !has("swaylock") { return println!("skipped, there is no swaylock"); }
        let m = crate::this_machine().unwrap();
        if desk.open(&*m, "foot sh -c 'cat > paper'").is_none() { return; }
        m.type_text("before\n").unwrap();
        let closed = |r: Result<()>| r.is_err_and(|e| e.downcast_ref() == Some(&Closed::Locked));
        for round in 0..2 {
            assert!(m.capture().is_ok());
            let locker = desk.run(Command::new("swaylock").args(["-c", "336699"]));
            let told = until(4000, || closed(m.capture().map(|_| ()))).unwrap_or_else(|| panic!("{kind}: nobody notices the lock"));
            println!("{kind}: the lock is noticed after {told:.0} ms");
            assert!(closed(m.type_text("secret\n")) && closed(m.move_to(5, 5)) && closed(m.button(MouseButton::Left, true)) && closed(m.controls().map(|_| ())));
            // Somebody who only comes now has to be told as well.
            assert!(closed(crate::this_machine().unwrap().capture().map(|_| ())));
            assert!(closed(m.capture().map(|_| ())));
            Command::new("kill").args(["-USR1", &locker.to_string()]).status().unwrap();
            let open = until(4000, || m.capture().is_ok()).unwrap_or_else(|| panic!("{kind}: the lock is gone and nobody notices"));
            println!("{kind}: the end of it after {open:.0} ms");
            m.type_text(&format!("after {round}\n")).unwrap();
        }
        until(2000, || desk.read("paper").ends_with("after 1"));
        assert_eq!(desk.read("paper"), "before\nafter 0\nafter 1", "{kind}");
    }
}

#[test]
fn whoever_uses_the_computer_is_noticed_and_we_are_not() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        if !has("wtype") { return println!("skipped, there is no wtype"); }
        let m = crate::this_machine().unwrap();
        if desk.open(&*m, "foot sh -c 'cat > paper'").is_none() { return; }
        let heard = Arc::new(Mutex::new(Vec::new()));
        let list = heard.clone();
        m.watch_hands(Box::new(move |t| lock(&list).push(t))).unwrap();
        for i in 0..20 {
            m.move_to(100 + i * 9, 100).unwrap();
            m.type_text("we are here ").unwrap();
            m.button(MouseButton::Left, true).unwrap();
            m.button(MouseButton::Left, false).unwrap();
            m.scroll(0, 1).unwrap();
        }
        sleep(ms(700));
        assert_eq!(*lock(&heard), [], "{kind}: our own input counts as somebody's");
        Command::new("wtype").arg("somebody").status().unwrap();
        let told = until(2000, || lock(&heard).contains(&Touch::Hands)).unwrap_or_else(|| panic!("{kind}: somebody types and nobody notices"));
        println!("{kind}: noticed {told:.0} ms after the last letter");
        // While we are busy ourselves.
        lock(&heard).clear();
        let mut other = Command::new("wtype").args(["-d", "40", "somebody types slowly"]).spawn().unwrap();
        until(3000, || { m.move_to(300, 200).unwrap(); sleep(ms(20)); m.move_to(310, 200).unwrap(); lock(&heard).contains(&Touch::Hands) }).unwrap_or_else(|| panic!("{kind}: our own input hides somebody"));
        other.wait().unwrap();
        lock(&heard).clear();
        // The end of the desktop ends this program too.
        desk.end();
        until(3000, || lock(&heard).contains(&Touch::Gone)).unwrap_or_else(|| panic!("{kind}: the end of the desktop goes unnoticed"));
        assert!(m.capture().is_err() && m.type_text("x").is_err() && m.windows().is_ok());
    }
}

#[test]
fn a_dark_screen_wakes_up_and_stays_lit_for_a_guest() {
    for kind in desktops() {
        let Some(mut desk) = Desk::start(kind, HANDHELD) else { continue };
        if let Some(p) = ["wlopm", "swayidle"].iter().find(|p| !has(p)) { return println!("skipped, there is no {p}"); }
        let m = crate::this_machine().unwrap();
        assert!(m.capture().is_ok());
        let dark = || String::from_utf8_lossy(&Command::new("wlopm").output().unwrap().stdout).contains("off");
        // Nobody switches it on again.
        Command::new("wlopm").args(["--off", "*"]).status().unwrap();
        until(2000, dark).expect("the screen stays on");
        sleep(ms(200));
        assert!(m.capture().is_err_and(|e| e.is::<screen::Dark>()), "{kind}");
        Command::new("wlopm").args(["--on", "*"]).status().unwrap();
        until(2000, || m.capture().is_ok()).unwrap_or_else(|| panic!("{kind}: no picture after the dark"));
        drop(m);
        // As Raspberry Pi OS does it when nobody has used the computer for a while. Only one program at a time may ask for the power of a screen, and this
        // test does it all the time, so it is asked for again when that was refused.
        let m = crate::this_machine().unwrap();
        let insist = |how: &str| format!("for i in $(seq 20); do wlopm {how} '*' 2>&1 | grep -q ERROR || break; sleep 0.01; done");
        desk.run(Command::new("swayidle").args(["-w", "timeout", "1", &insist("--off"), "resume", &insist("--on")]));
        until(6000, dark).unwrap_or_else(|| panic!("{kind}: the screen does not go dark"));
        let t = Instant::now();
        m.capture().unwrap_or_else(|e| panic!("{kind}: {e:#}"));
        println!("{kind}: a dark screen shows a picture after {:.0?}", t.elapsed());
        // As somebody does it who looks at the screen all the time.
        assert!(until(3000, || { m.changes(); sleep(ms(20)); dark() }).is_none(), "{kind}: the screen goes dark in front of a guest");
        until(9000, dark).unwrap_or_else(|| panic!("{kind}: the screen stays lit for ever"));
    }
}

#[test]
fn with_two_screens_it_is_the_one_in_the_corner() {
    for kind in desktops() {
        let Some(mut desk) = Desk::with_screens(kind, 2) else { continue };
        if !has("grim") { return println!("skipped, there is no grim"); }
        // The first one stands on the right and lower than the other, and is drawn twice as large.
        desk.outputs("--output HEADLESS-2 --custom-mode 640x400 --pos 0,0 --output HEADLESS-1 --custom-mode 800x480 --scale 2 --pos 640,100");
        let m = crate::this_machine().unwrap();
        let screens = |s: &str| { sleep(ms(300)); still(&*m); (m.size(), grim_with(&["-o", s])) };
        let same = |s: &str| { let (size, theirs) = screens(s); let ours = m.capture().unwrap(); ((ours.w, ours.h) == size) && different(&ours, &theirs) == 0 };
        assert_eq!(m.size(), (640, 400), "{kind}");
        m.move_to(300, 200).unwrap();
        if desk.open(&*m, MOUSE).is_none() { return; }
        assert!(same("HEADLESS-2"), "{kind}");
        let hits = |x: i32, y: i32| {
            let since = reports(&desk).len();
            until(4000, || { m.move_to(x - 9, y).unwrap(); m.move_to(x, y).unwrap(); sleep(ms(20)); reports(&desk).len() > since }).unwrap_or_else(|| panic!("{kind}: nothing arrives at {x}, {y}"));
            let last = *reports(&desk).last().unwrap();
            assert!(last.1.abs_diff(x) <= 9 && last.2.abs_diff(y) <= 9, "{kind}: {x}, {y} came out as {last:?}");
        };
        for (x, y) in [(20, 380), (620, 20), (320, 200)] { hits(x, y); }
        // Now they change their places while somebody looks. The window goes along with one of them, or stays where it is.
        desk.outputs("--output HEADLESS-1 --pos 0,0 --output HEADLESS-2 --pos 400,50");
        until(3000, || m.size() == (800, 480)).unwrap_or_else(|| panic!("{kind}: {:?}", m.size()));
        assert!(same("HEADLESS-1"), "{kind}");
        // And one is pulled out.
        desk.output("--off");
        until(3000, || m.size() == (640, 400)).unwrap_or_else(|| panic!("{kind}: {:?}", m.size()));
        until(3000, || m.capture().is_ok_and(|f| (f.w, f.h) == (640, 400))).unwrap_or_else(|| panic!("{kind}: no picture of the other screen"));
        assert!(same("HEADLESS-2"), "{kind}");
        for (x, y) in [(20, 380), (620, 20)] { hits(x, y); }
        println!("{kind}: two screens can change their places and one of them can go");
    }
}

#[test]
fn programs_open_by_their_names_and_the_screen_can_be_locked() {
    for kind in desktops() {
        let Some(desk) = Desk::start(kind, HANDHELD) else { continue };
        let m = crate::this_machine().unwrap();
        if !has("mousepad") { println!("skipped, there is no mousepad"); } else {
            assert!(m.open("mousepad").unwrap().starts_with("opened"));
            until(20_000, || m.windows().unwrap().iter().any(|w| w.front && w.app.to_lowercase().contains("mousepad"))).unwrap_or_else(|| panic!("{kind}: no window comes"));
        }
        assert!(m.open("a program that nobody has").is_err());
        if !has("swaylock") { return println!("skipped, there is no swaylock"); }
        // Nobody passes the word on here, so a program that locks has to be found.
        let t = Instant::now();
        m.power(Power::Lock).unwrap();
        println!("{kind}: locked after {:.0?}", t.elapsed());
        assert!(m.capture().is_err_and(|e| e.downcast_ref() == Some(&Closed::Locked)), "{kind}");
        // It has gone into the background. An older half of it only checks passwords, and must not be disturbed.
        let of_ours = |p: &u32| fs::read(format!("/proc/{p}/comm")).is_ok_and(|c| c == b"swaylock\n") && fs::read(format!("/proc/{p}/environ")).is_ok_and(|e| String::from_utf8_lossy(&e).contains(&*desk.folder.to_string_lossy()));
        let locker = fs::read_dir("/proc").unwrap().flatten().filter_map(|p| p.file_name().to_str()?.parse::<u32>().ok()).filter(of_ours).max().expect("swaylock has ended");
        Command::new("kill").args(["-USR1", &locker.to_string()]).status().unwrap();
        until(4000, || m.capture().is_ok()).unwrap_or_else(|| panic!("{kind}: it stays locked"));
    }
}

/// Does what is written to it, line by line, on the desktop that is running. For trying things out: by_hand --ignored --nocapture
#[test]
#[ignore = "a tool"]
fn by_hand() {
    let m = crate::this_machine().unwrap();
    let mut line = String::new();
    while std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
        let (word, rest) = line.trim_end_matches('\n').split_once(' ').unwrap_or((line.trim(), ""));
        let n: Vec<i32> = rest.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        let t = Instant::now();
        let done = match word {
            "move" => m.move_to(n[0], n[1]).map(|_| String::new()),
            "click" => m.button(MouseButton::Left, true).and_then(|_| m.button(MouseButton::Left, false)).map(|_| String::new()),
            "right" => m.button(MouseButton::Right, true).and_then(|_| m.button(MouseButton::Right, false)).map(|_| String::new()),
            "down" => m.button(MouseButton::Left, true).map(|_| String::new()),
            "up" => m.button(MouseButton::Left, false).map(|_| String::new()),
            "scroll" => m.scroll(n[0], n[1]).map(|_| String::new()),
            "key" => crate::keys::parse(rest).and_then(|c| m.chord(&c)).map(|_| String::new()),
            "type" => m.type_text(rest).map(|_| String::new()),
            "sleep" => { sleep(ms(n[0] as u64)); Ok(String::new()) }
            "shot" => m.capture().and_then(|f| { fs::write(rest, f.jpeg(92)?)?; Ok(format!("{} x {}", f.w, f.h)) }),
            "capture" => m.capture().map(|f| format!("{} x {}", f.w, f.h)),
            "windows" => m.windows().map(|w| w.iter().map(|w| format!("\n  {w:?}")).collect()),
            "controls" => m.controls().map(|c| format!("{} {}", c.all, c.list.iter().map(|c| format!("\n  {} {:?} [{}] {:?}", c.role, c.name, c.value, c.rect)).collect::<String>())),
            "focus" => m.focus(n[0] as u64).map(|_| String::new()),
            "close" => m.close(n[0] as u64).map(|_| String::new()),
            "open" => m.open(rest),
            "frame" => m.show_frame(rest == "on").map(|_| String::new()),
            "awake" => m.stay_awake(rest == "on").map(|_| String::new()),
            "changes" => Ok(m.changes().to_string()),
            "size" => Ok(format!("{:?} pointer {:?}", m.size(), m.pointer())),
            "watch" => m.watch_hands(Box::new(|t| println!("  touch {t:?}"))).map(|_| String::new()),
            _ => Ok("?".into()),
        };
        println!("{} -> {} ({:.2} ms)", line.trim(), done.unwrap_or_else(|e| format!("ERROR {e:#}")), t.elapsed().as_secs_f64() * 1e3);
        line.clear();
    }
}
