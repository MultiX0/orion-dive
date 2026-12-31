//! The loop on the host, with a screen that the test draws itself.

mod common;

use std::{sync::{Arc, atomic::Ordering::SeqCst}, time::{Duration, Instant}};

use anyhow::Result;
use common::{Dice, Stage, compare, desk, fill, write};
use dive_host::{Closed, Frame};
use dive_video::{Blind, Decoder, Encoded, Picture, Sight, View, watch_screen};
use tokio::{sync::watch, task::JoinHandle, time::{sleep, timeout}};

#[derive(Debug, PartialEq)]
enum Came { Picture(u32, Encoded), Pointer(f32, f32), Blind(u32, Blind) }

/// Both ends: the loop, and a controller that unpacks and reports.
struct Show {
    stage: Arc<Stage>,
    view: watch::Sender<Option<View>>,
    got: watch::Sender<u32>,
    sight: Sight,
    run: JoinHandle<Result<()>>,
    decoder: Decoder,
    picture: Picture,
    reports: bool,
}

const VIEW: View = View { w: 640, h: 400, fps: 30 };

impl Show {
    fn new(screen: Frame, view: Option<View>, tells: bool) -> Self {
        let stage = Arc::new(Stage::new(screen, tells));
        let ((view, v), (got, g), (o, sight)) = (watch::channel(view), watch::channel(0), dive_video::channel(4, 0));
        let run = tokio::spawn(watch_screen(stage.clone(), v, g, o));
        Self { stage, view, got, sight, run, decoder: Decoder::new().unwrap(), picture: Picture::default(), reports: true }
    }

    /// What comes within some milliseconds, unpacked and reported.
    async fn within(&mut self, ms: u64) -> Option<Came> {
        let Sight { pictures, pointer, blind } = &mut self.sight;
        let next = async {
            loop {
                tokio::select! {
                    live = pictures.recv() => return live.map(|l| Came::Picture(l.n, l.encoded)),
                    news = pointer.changed() => { news.ok()?; let (x, y) = *pointer.borrow_and_update(); return Some(Came::Pointer(x, y)); }
                    news = blind.changed() => { news.ok()?; if let Some((n, why)) = *blind.borrow_and_update() { return Some(Came::Blind(n, why)); } }
                }
            }
        };
        let came = timeout(Duration::from_millis(ms), next).await.ok()??;
        if let Came::Picture(n, encoded) = &came {
            assert!(self.decoder.decode(&encoded.data, &mut self.picture).unwrap());
            if self.reports { self.got.send(*n).unwrap(); }
        }
        Some(came)
    }

    /// The next picture. A busy computer may take its time.
    async fn next(&mut self) -> (u32, Encoded) {
        loop { if let Came::Picture(n, e) = self.within(8000).await.expect("no picture came") { return (n, e); } }
    }

    /// Everything until nothing comes any more.
    async fn rest(&mut self) -> Vec<Came> {
        let mut all = Vec::new();
        while let Some(c) = self.within(800).await { all.push(c); }
        all
    }

    /// The picture shows what is on the screen now, and shows it well.
    fn true_to_life(&self) -> bool { compare(&self.stage.screen.lock().unwrap(), &self.picture).light > 37.0 }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_begins_full_goes_on_with_changes_and_is_silent_in_between() {
    let mut show = Show::new(desk(640, 400, 4), Some(VIEW), true);
    let (n, first) = show.next().await;
    assert!(n == 1 && first.key && (first.w, first.h) == (640, 400));
    assert!(show.rest().await.iter().all(|c| matches!(c, Came::Pointer(..) | Came::Picture(_, Encoded { key: false, .. }))));
    assert!(show.true_to_life());
    let taken = show.stage.taken.load(SeqCst);
    assert_eq!(show.within(1500).await, None);
    assert_eq!(show.stage.taken.load(SeqCst), taken, "it looked although nothing had changed");

    // Letters, one after the other.
    let (mut dice, mut bytes, mut times) = (Dice(3), 0, Vec::new());
    for i in 0..12 {
        show.stage.draw(|f| { fill(f, 60 + 8 * i, 92, 5, 1, [190, 0, 0]); write(f, 60 + 8 * i, 95, 16, 16, [0; 3], &mut dice) });
        let start = Instant::now();
        let (_, letter) = show.next().await;
        times.push(start.elapsed());
        assert!(!letter.key && show.true_to_life());
        bytes += letter.data.len();
        sleep(Duration::from_millis(90)).await;
    }
    times.sort();
    println!("{} bytes for a letter, unpacked after {:.0?}", bytes / 12, times[6]);
    assert!(bytes / 12 < 1000);

    // The count grows, but the screen looks the same.
    show.stage.draw(|_| {});
    assert_eq!(show.within(400).await, None);
    // The pointer moves over a still screen.
    *show.stage.pointer.lock().unwrap() = (320, 399);
    assert_eq!(show.rest().await, [Came::Pointer(320.5 / 640.0, 399.5 / 400.0)]);

    drop(show.sight);
    timeout(Duration::from_secs(5), show.run).await.expect("it goes on without a reader").unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_view_pauses_changes_and_asks_for_a_full_picture() {
    let mut show = Show::new(desk(1280, 800, 4), None, true);
    assert_eq!(show.within(400).await, None);
    assert_eq!(show.stage.taken.load(SeqCst), 0);
    let narrow = View { w: 300, ..VIEW };
    // Also the same view again. That is how a controller asks after a loss.
    for (view, size) in [(VIEW, (640, 400)), (narrow, (300, 188)), (narrow, (300, 188)), (VIEW, (640, 400))] {
        show.view.send(Some(view)).unwrap();
        let (_, picture) = show.next().await;
        assert!(picture.key && (picture.w, picture.h) == size);
        show.rest().await;
    }
    show.view.send(None).unwrap();
    show.rest().await;
    show.stage.draw(|f| fill(f, 0, 0, 500, 500, [255, 0, 0]));
    assert_eq!(show.within(400).await, None);
    show.view.send(Some(VIEW)).unwrap();
    assert!(show.next().await.1.key && show.picture.rgba[0] > 250);

    // Another resolution of the screen itself, with a picture of another size and with the same.
    for (w, h, size) in [(800, 500, (640, 400)), (1600, 1000, (640, 400)), (400, 800, (200, 400))] {
        show.stage.draw(|f| *f = desk(w, h, 8));
        let (_, picture) = show.next().await;
        assert_eq!((picture.w, picture.h), size);
        show.rest().await;
        let screen = show.stage.screen.lock().unwrap().clone();
        assert!(compare(&screen.fit(VIEW.w, VIEW.h, false).unwrap(), &show.picture).light > 37.0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_reports_it_stops_and_goes_on_with_the_newest() {
    let mut show = Show::new(desk(640, 400, 4), Some(VIEW), true);
    show.rest().await;
    show.reports = false;
    let mut sent = Vec::new();
    for i in 0..30 {
        show.stage.draw(|f| fill(f, i * 10, 200, 10, 90, [i as u8 * 8, 200, 0]));
        if let Some(Came::Picture(n, _)) = show.within(60).await { sent.push(n); }
    }
    println!("{} pictures on the way without a report", sent.len());
    assert!((1..=4).contains(&sent.len()));
    assert!(!show.true_to_life());
    show.reports = true;
    show.got.send(sent[sent.len() - 1]).unwrap();
    show.rest().await;
    assert!(show.true_to_life(), "the newest state never came");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failure_is_forgiven_however_long_it_lasts() {
    let mut show = Show::new(desk(640, 400, 4), Some(VIEW), true);
    show.rest().await;
    // A moment, as when the screen changes its size, is no news. What lasts is told once.
    for (ms, told, colour) in [(500, 0, [9, 9, 250]), (8000, 1, [9, 250, 9])] {
        show.stage.broken.store(true, SeqCst);
        show.stage.draw(|f| fill(f, 0, 0, 90, 90, colour));
        let (start, mut blind) = (Instant::now(), 0);
        while start.elapsed() < Duration::from_millis(ms) { blind += matches!(show.within(100).await, Some(Came::Blind(_, Blind::Broken))) as u32; }
        assert_eq!(blind, told);
        show.stage.broken.store(false, SeqCst);
        assert!(show.next().await.1.key);
        show.rest().await;
        assert!(show.true_to_life());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_screen_that_nobody_may_see_says_so_at_once() {
    let mut show = Show::new(desk(640, 400, 4), Some(VIEW), true);
    let (mut last, _) = show.next().await;
    for c in show.rest().await { if let Came::Picture(n, _) = c { last = n; } }
    for why in [Closed::Locked, Closed::Asks] {
        *show.stage.closed.lock().unwrap() = Some(why);
        show.stage.draw(|f| fill(f, 0, 0, 90, 90, [9, 9, 250]));
        assert_eq!(show.within(3000).await, Some(Came::Blind(last, Blind::Closed(why))));
        assert_eq!(show.within(700).await, None, "it is told once");
    }
    *show.stage.closed.lock().unwrap() = None;
    let (n, picture) = show.next().await;
    assert!(n == last + 1 && picture.key);
    show.rest().await;
    assert!(show.true_to_life() && show.sight.blind.borrow().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_machine_that_does_not_tell_is_found_out() {
    let mut show = Show::new(desk(640, 400, 4), Some(VIEW), false);
    show.rest().await;
    let start = Instant::now();
    show.stage.draw(|f| fill(f, 0, 0, 90, 90, [9, 9, 250]));
    show.next().await;
    println!("noticed after {:.1} s", start.elapsed().as_secs_f64());
    // From now on it looks by itself.
    for i in 0..3 {
        sleep(Duration::from_millis(1500)).await;
        let start = Instant::now();
        show.stage.draw(|f| fill(f, 100 * i, 100, 90, 90, [9, 9, 250]));
        show.next().await;
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_loop_leaves_no_thread_behind() {
    let show = Show::new(desk(640, 400, 4), Some(VIEW), true);
    sleep(Duration::from_millis(300)).await;
    show.run.abort();
    let start = Instant::now();
    // The machine is held by the test, and by the loop and its thread as long as they live.
    while Arc::strong_count(&show.stage) > 1 { assert!(start.elapsed() < Duration::from_secs(5), "the thread goes on"); sleep(Duration::from_millis(10)).await; }
}
