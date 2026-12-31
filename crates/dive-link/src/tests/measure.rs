//! Numbers instead of yes or no: cargo test --release -p dive-link measure -- --ignored --nocapture --test-threads 1

use std::{sync::Arc, time::Duration};

use tokio::{sync::Mutex, task::JoinHandle, time::{Instant, sleep_until, timeout_at}};

use super::{connected, device, far_device, line::{Line, Rules}};
use crate::{Packet, Session, pair::Keys};

fn show(what: &str, mut times: Vec<Duration>) {
    times.sort_unstable();
    let at = |part: f64| times[((times.len() - 1) as f64 * part) as usize];
    println!("{what}: least {:.2?}, median {:.2?}, 95% {:.2?}, most {:.2?} of {}", at(0.0), at(0.5), at(0.95), at(1.0), times.len());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn measure_one_computer() {
    let mut times = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        Keys::of("K7QF2MXD".into()).await.unwrap();
        times.push(start.elapsed());
    }
    show("stretching the code", times);

    let (host, phone) = (device().await, device().await);
    let id = host.id();
    let accepting = host.link.clone();
    let hosts = tokio::spawn(async move {
        let mut all = Vec::new();
        for _ in 0..200 { all.push(accepting.accept(&|_| true).await.unwrap()); }
        all
    });
    let mut times = Vec::new();
    for _ in 0..200 {
        let start = Instant::now();
        let session = phone.connect(&id, Duration::from_secs(5)).await.unwrap();
        times.push(start.elapsed());
        session.close("measured");
    }
    show("connecting", times);
    drop(hosts);

    let host = device().await;
    let (there, here) = connected(&phone, &host).await;
    let echo = here.clone();
    tokio::spawn(async move { while let Some(n) = echo.receive::<u32>().await { echo.send(&n).await.unwrap(); } });
    let mut times = Vec::new();
    for n in 0..5000u32 {
        let start = Instant::now();
        there.send(&n).await.unwrap();
        assert_eq!(there.receive::<u32>().await, Some(n));
        times.push(start.elapsed());
    }
    show("control message there and back", times);

    for (size, count) in [(20_000, 5000), (200_000, 1500), (3 << 20, 150)] {
        let from = here.clone();
        let data = vec![7; size];
        let start = Instant::now();
        let sender = tokio::spawn(async move { for n in 0..count { from.send_picture(Packet { n, key: false, w: 1, h: 1, data: data.clone() }).await.unwrap(); } });
        for n in 0..count { assert_eq!(there.receive_picture().await.unwrap().n, n); }
        let time = start.elapsed().as_secs_f64();
        println!("pictures of {size} bytes: {:.0} MB/s, {:.0} pictures/s", (size * count as usize) as f64 / time / 1e6, count as f64 / time);
        sender.await.unwrap();
    }
}

/// A host that makes a new picture every 33 ms, or as soon as the last one is taken over.
struct Film { made: Arc<Mutex<Vec<Instant>>>, task: JoinHandle<()> }

impl Film {
    fn new(from: Session, size: usize) -> Self {
        let made = Arc::new(Mutex::new(Vec::new()));
        let births = made.clone();
        let task = tokio::spawn(async move {
            for n in 0.. {
                let next = Instant::now() + Duration::from_millis(33);
                births.lock().await.push(Instant::now());
                if from.send_picture(Packet { n, key: false, w: 1, h: 1, data: vec![7; size] }).await.is_err() { break; }
                sleep_until(next).await;
            }
        });
        Self { made, task }
    }

    /// How old the pictures are that arrive until then.
    async fn ages(&self, there: &Session, until: Instant) -> Vec<Duration> {
        let mut ages = Vec::new();
        while let Ok(got) = timeout_at(until, there.receive_picture()).await { ages.push(self.made.lock().await[got.unwrap().n as usize].elapsed()); }
        ages
    }
}

impl Drop for Film {
    fn drop(&mut self) { self.task.abort(); }
}

/// How old pictures are when they arrive over a line that cannot carry them all, and how long control messages need meanwhile.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn measure_slow_line() {
    for (rate, delay, room, lost, size) in [
        (0.4, 160, 1000, 0, 5), (0.4, 160, 1000, 0, 50),
        (2.0, 40, 64, 0, 5), (2.0, 40, 64, 0, 20), (2.0, 40, 64, 0, 60), (2.0, 40, 512, 0, 20), (2.0, 40, 64, 100, 20),
        (10.0, 40, 64, 0, 30), (10.0, 40, 512, 0, 100), (10.0, 5, 64, 0, 100), (10.0, 40, 512, 50, 100),
        (50.0, 25, 512, 0, 40), (50.0, 25, 512, 0, 400), (50.0, 25, 512, 200, 400),
    ] {
        let (phone, host) = (device().await, far_device().await);
        let rules = Rules { rate: (rate * 125_000.0) as usize, delay: Duration::from_millis(delay), room: room * 1000, lost, ..Rules::default() };
        let size = size * 1000;
        let _line = Line::before(&host, rules).await;
        let (there, here) = connected(&phone, &host).await;
        let echo = here.clone();
        tokio::spawn(async move { while let Some(n) = echo.receive::<u32>().await { if echo.send(&n).await.is_err() { break; } } });
        let film = Film::new(here, size);
        // The first seconds go into finding the speed of the line.
        let (from, to) = (Instant::now() + Duration::from_secs(4), Instant::now() + Duration::from_secs(14));
        let asking = there.clone();
        let asker = tokio::spawn(async move {
            let mut times = Vec::new();
            sleep_until(from).await;
            while Instant::now() < to {
                let start = Instant::now();
                asking.send(&1u32).await.unwrap();
                asking.receive::<u32>().await.unwrap();
                times.push(start.elapsed());
                sleep_until(start + Duration::from_millis(100)).await;
            }
            times
        });
        film.ages(&there, from).await;
        let ages = film.ages(&there, to).await;
        let alone = Duration::from_secs_f64(size as f64 / rules.rate as f64) + rules.delay;
        let part = (ages.len() * size) as f64 / (to - from).as_secs_f64() / rules.rate as f64;
        println!("{rate} Mbit/s, {delay} ms each way, {room} kB of room, one in {lost} lost, pictures of {size}, {:.0}% of the line used, at best {alone:.0?} old", part * 100.0);
        show("    pictures", ages);
        show("    control ", asker.await.unwrap());
    }
}

/// What happens to the pictures when the line changes under way: longer, slower, faster.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn measure_changing_line() {
    let (phone, host) = (device().await, far_device().await);
    let line = Line::before(&host, Rules { room: 512_000, ..Rules::default() }).await;
    let (there, here) = connected(&phone, &host).await;
    let film = Film::new(here, 40_000);
    for (rate, delay) in [(10, 10), (10, 80), (2, 80), (20, 80), (20, 10)] {
        line.set(|rules| (rules.rate, rules.delay) = (rate * 125_000, Duration::from_millis(delay)));
        println!("{rate} Mbit/s, {delay} ms each way");
        for half in 1..=10 {
            let ages = film.ages(&there, Instant::now() + Duration::from_millis(500)).await;
            print!("    {:.1} s: {} pictures, ", half as f64 / 2.0, ages.len());
            if ages.is_empty() { println!("none"); } else { show("ages", ages); }
        }
    }
}
