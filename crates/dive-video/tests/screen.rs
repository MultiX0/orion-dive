//! A real desktop on a virtual screen: a terminal in which somebody types, watched through the whole chain.
#![cfg(target_os = "linux")]

mod common;

use std::{io::{BufRead, BufReader}, process::{Child, Command, Stdio}, sync::Arc, thread, time::{Duration, Instant}};

use common::compare;
use dive_host::{Frame, Machine, this_machine};
use dive_video::{Decoder, Encoder, Live, Picture, Sight, View, watch_screen};
use tokio::{sync::watch, time::timeout};

/// Programs that end with the test.
struct Desktop(Vec<Child>);

impl Drop for Desktop { fn drop(&mut self) { for c in self.0.iter_mut().rev() { let _ = c.kill(); let _ = c.wait(); } } }

impl Desktop {
    /// Nothing on a computer without the programs for it.
    fn start(size: &str) -> Option<Self> {
        let quiet = |c: &mut Command| c.stderr(Stdio::null()).spawn();
        let Ok(mut x) = quiet(Command::new("Xvfb").args(["-displayfd", "1", "-screen", "0", size, "-nolisten", "tcp"]).stdout(Stdio::piped())) else { println!("skipped, there is no Xvfb"); return None };
        let mut line = String::new();
        BufReader::new(x.stdout.take()?).read_line(&mut line).ok()?;
        // SAFETY: the only test of this program, and no other thread runs yet.
        unsafe { std::env::set_var("DISPLAY", format!(":{}", line.trim())); }
        let mut desktop = Self(vec![x]);
        let text = "cat /etc/services; exec cat";
        for args in [["-geometry", "90x40+20+20", "-bg", "white", "-fg", "black"], ["-geometry", "80x24+560+300", "-bg", "#1d1f27", "-fg", "#d6d6cd"]] {
            let Ok(c) = quiet(Command::new("xterm").args(["-fa", "DejaVu Sans Mono", "-fs", "10"]).args(args).args(["-e", "sh", "-c", text])) else { println!("skipped, there is no xterm"); return None };
            desktop.0.push(c);
        }
        thread::sleep(Duration::from_secs(3));
        Some(desktop)
    }
}

/// Set PICTURES to a folder to get every original with its copy on the right.
fn save(name: &str, original: &Frame, copy: &Picture) {
    let Ok(folder) = std::env::var("PICTURES") else { return };
    let row = original.w as usize * 4;
    let data: Vec<u8> = original.data.chunks_exact(row).zip(copy.rgba.chunks_exact(row))
        .flat_map(|(a, b)| a.as_chunks::<4>().0.iter().map(|p| [p[2], p[1], p[0]]).chain(b.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]])).collect::<Vec<_>>()).flatten().collect();
    let mut png = png::Encoder::new(std::fs::File::create(format!("{folder}/{name}.png")).unwrap(), original.w * 2, original.h);
    png.set_color(png::ColorType::Rgb);
    png.write_header().unwrap().write_image_data(&data).unwrap();
}

/// The processor time used so far by this thread.
fn used() -> f64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: writes into `t`.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t); }
    t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
}

/// The same for the threads of the host: the one that looks and compresses, and the one that hears of changes.
fn used_by_host() -> f64 {
    let read = |t: &std::path::Path, name| std::fs::read_to_string(t.join(name)).unwrap_or_default();
    std::fs::read_dir("/proc/self/task").unwrap().map(|t| t.unwrap().path()).filter(|t| matches!(read(t, "comm").trim(), "eyes" | "news"))
        .filter_map(|t| read(&t, "schedstat").split_whitespace().next()?.parse::<f64>().ok()).sum::<f64>() / 1e9
}

/// The same for another program, in steps of 10 ms.
fn used_by(pid: u32) -> f64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat.rsplit(')').next().unwrap().split_whitespace().skip(11).take(2).map(|t| t.parse::<f64>().unwrap()).sum::<f64>() / 100.0
}

/// Set SCREEN to 1920x1080 to measure a larger one.
#[test]
fn a_desktop_is_readable_and_typing_is_cheap_and_quick() {
    let Some(desktop) = Desktop::start(&format!("{}x24", std::env::var("SCREEN").as_deref().unwrap_or("1280x800"))) else { return };
    let machine: Arc<dyn Machine> = this_machine().unwrap().into();
    machine.move_to(900, 500).unwrap();
    machine.button(dive_host::MouseButton::Left, true).unwrap();
    machine.button(dive_host::MouseButton::Left, false).unwrap();
    thread::sleep(Duration::from_millis(500));

    let mut times: Vec<_> = (0..100).map(|_| { let (at, before) = (Instant::now(), used()); machine.capture().unwrap(); ((used() - before) * 1e3, at.elapsed().as_secs_f64() * 1e3) }).collect();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("capture: {:.2} ms of the processor at best, {:.2} in the middle, and {:.2} until it is there", times[0].0, times[50].0, times[50].1);

    let screen = machine.capture().unwrap();
    let views = if screen.w == 1920 { [(1920, 1080), (1280, 720), (832, 468)] } else { [(1280, 800), (1152, 720), (768, 480)] };
    for (w, h) in views {
        let (mut encoder, mut decoder, mut p) = (Encoder::new().unwrap(), Decoder::new().unwrap(), Picture::default());
        let e = encoder.encode(&screen, View { w, h, fps: 30 }, 60_000_000, true).unwrap();
        decoder.decode(&e.data, &mut p).unwrap();
        let original = screen.fit(w, h, false).unwrap();
        let like = compare(&original, &p);
        println!("{} x {}: {} KB, {like}", e.w, e.h, e.data.len() / 1000);
        save(&format!("terminals-{}", e.w), &original, &p);
        assert!(like.light > 38.0 && like.edges > 0.97);
    }
    let server = desktop.0[0].id();
    for (w, h) in views {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(watch_work(machine.clone(), View { w, h, fps: 30 }, server));
    }
}

/// The controller's end.
struct Viewer { sight: Sight, got: watch::Sender<u32>, decoder: Decoder, picture: Picture, unpacking: f64, pictures: usize, bytes: usize }

impl Viewer {
    /// When the next picture came.
    async fn next(&mut self, wait: Duration) -> Option<Instant> {
        let Live { n, encoded } = timeout(wait, self.sight.pictures.recv()).await.ok()??;
        let (at, before) = (Instant::now(), used());
        self.decoder.decode(&encoded.data, &mut self.picture).unwrap();
        self.got.send(n).unwrap();
        self.unpacking += used() - before;
        (self.pictures, self.bytes) = (self.pictures + 1, self.bytes + encoded.data.len());
        Some(at)
    }
}

/// What the host, the decoder and the X server have used so far, and how much has come: pictures and bytes.
fn all_used(viewer: &Viewer, server: u32) -> [f64; 5] { [used_by_host(), viewer.unpacking, used_by(server), viewer.pictures as f64, viewer.bytes as f64] }

fn tell(what: &str, start: Instant, before: [f64; 5], after: [f64; 5]) {
    let [host, back, server, pictures, bytes] = std::array::from_fn(|i| (after[i] - before[i]) / start.elapsed().as_secs_f64());
    println!("  {what}: the host {:.1} % of a core, the decoder {:.1} %, the X server {:.1} %, {pictures:.1} pictures and {bytes:.0} bytes a second", host * 100.0, back * 100.0, server * 100.0);
}

async fn watch_work(machine: Arc<dyn Machine>, view: View, server: u32) {
    let ((_view, v), (got, g), (o, sight)) = (watch::channel(Some(view)), watch::channel(0), dive_video::channel(4, 0));
    let run = tokio::spawn(watch_screen(machine.clone(), v, g, o));
    let mut viewer = Viewer { sight, got, decoder: Decoder::new().unwrap(), picture: Picture::default(), unpacking: 0.0, pictures: 0, bytes: 0 };
    while viewer.next(Duration::from_millis(1500)).await.is_some() {}
    println!("seen as {} x {}", viewer.picture.w, viewer.picture.h);

    let (start, before) = (Instant::now(), all_used(&viewer, server));
    assert!(viewer.next(Duration::from_secs(4)).await.is_none(), "a still screen sends pictures");
    tell("still", start, before, all_used(&viewer, server));

    // Ten letters a second, then a page that is turned by five lines twenty times a second.
    let mut letters = "the quick brown fox jumps over the lazy dog ".chars().map(String::from).cycle();
    for (what, gap) in [("typing", 100), ("scrolling", 50)] {
        let (start, before) = (Instant::now(), all_used(&viewer, server));
        for i in 0..5000 / gap {
            let (m, letter) = (machine.clone(), letters.next().unwrap());
            tokio::task::spawn_blocking(move || if gap == 100 { m.type_text(&letter) } else { m.scroll(0, if i / 30 % 2 == 0 { -1 } else { 1 }) }).await.unwrap().unwrap();
            while let Some(left) = (start + Duration::from_millis(gap) * (i as u32 + 1)).checked_duration_since(Instant::now()) { viewer.next(left).await; }
        }
        let after = all_used(&viewer, server);
        tell(what, start, before, after);
        // A computer that is busy with other things shows fewer pictures, but it shows them.
        assert!(after[3] - before[3] > 5.0, "{what} is not shown");
        assert!(gap == 50 || after[4] - before[4] < 100_000.0, "typing takes too many bytes");
    }

    // The same again, but somebody looks closely when the screen changes.
    let (mut late, mut from_key) = (Vec::new(), Vec::new());
    for _ in 0..40 {
        while viewer.next(Duration::from_millis(100)).await.is_some() {}
        let (m, letter) = (machine.clone(), letters.next().unwrap());
        let (key, change) = tokio::task::spawn_blocking(move || {
            let (key, before) = (Instant::now(), m.changes());
            m.type_text(&letter).unwrap();
            while m.changes() == before && key.elapsed() < Duration::from_secs(1) { thread::sleep(Duration::from_micros(100)); }
            (key, Instant::now())
        }).await.unwrap();
        let Some(packet) = viewer.next(Duration::from_secs(2)).await else { continue };
        late.push(packet.saturating_duration_since(change).as_secs_f64() * 1e3);
        from_key.push((packet - key).as_secs_f64() * 1e3);
    }
    for (name, times) in [("change to packet", &mut late), ("key to packet", &mut from_key)] {
        times.sort_by(f64::total_cmp);
        println!("  {name}: {:.1} ms in the middle, {:.1} for 95 of 100", times[times.len() / 2], times[times.len() * 95 / 100]);
    }
    assert!(late.len() > 20);
    save(&format!("typed-{}", viewer.picture.w), &machine.capture().unwrap().fit(view.w, view.h, false).unwrap(), &viewer.picture);
    drop(viewer);
    timeout(Duration::from_secs(5), run).await.unwrap().unwrap().unwrap();
}
