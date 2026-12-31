//! What strangers and hostile devices could try, and lines that break at the worst moment.

use std::time::Duration;

use dive_proto::{ALPN, Card, PAIR_ALPN, Quick, ToHost};
use iroh::endpoint::Connection;
use tokio::{runtime::Handle, task::JoinSet, time::{Instant, sleep, timeout}};

use super::{SOON, card, connected, device, far_device, line::{Line, Rules}};
use crate::{LOST, Link, Packet, PairError, Session, pair::{Greeting, Keys}, session::frame};

fn picture(n: u32, size: usize) -> Packet { Packet { n, key: true, w: 1920, h: 1200, data: vec![n as u8; size] } }

/// The bare connection of a device that does not keep to the rules, and the host's end of it.
async fn rogue(link: &Link, host: &Link) -> (Connection, Session) {
    let net = &link.inner.net;
    let everybody = |_: &str| true;
    // The door is open from the first `accept` on.
    let (here, conn) = tokio::join!(biased; timeout(SOON, host.accept(&everybody)), net.endpoint.connect(net.address(host.inner.net.endpoint.id()), ALPN));
    (conn.unwrap(), here.unwrap().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn unfinished_greetings_do_not_lock_the_door() {
    let (host, phone, stranger) = (far_device().await, device().await, device().await);
    let id = host.id();
    let line = Line::before(&host, Rules { mute: true, ..Rules::default() }).await;
    let everybody = |id: &str| id == phone.id();
    let accept = host.accept(&everybody);
    let attack = async {
        let mut tries = JoinSet::new();
        for _ in 0..100 { let (link, id) = (stranger.link.clone(), id.clone()); tries.spawn(async move { let _ = link.connect(&id, SOON).await; }); }
        sleep(Duration::from_millis(500)).await;
        line.set(|rules| rules.open = false);
        tries.shutdown().await;
        sleep(Duration::from_millis(300)).await;
        line.set(|rules| (rules.open, rules.mute) = (true, false));
        let start = Instant::now();
        let there = phone.connect(&id, SOON).await.unwrap();
        assert!(start.elapsed() < Duration::from_millis(2500), "{:?}", start.elapsed());
        there
    };
    let (here, _there) = tokio::join!(accept, attack);
    assert_eq!(here.unwrap().peer(), phone.id());
}

#[tokio::test]
async fn answer_that_got_lost_can_be_asked_for_again() {
    let (host, phone, tablet) = (device().await, device().await, device().await);
    let mut code = host.invite(card("Desk")).await.unwrap();
    let text = code.code().to_string();
    let keys = Keys::of(text.clone()).await.unwrap();
    let net = &phone.inner.net;
    let conn = net.endpoint.connect(net.address(keys.pair.public()), PAIR_ALPN).await.unwrap();
    let (mut out, back) = conn.open_bi().await.unwrap();
    let greeting = Greeting { card: Card { id: phone.id(), ..card("Phone") }, proof: keys.proof("controller", net.endpoint.id(), keys.pair.public()).into() };
    out.write_all(&frame(&greeting, 4096).unwrap()).await.unwrap();
    assert_eq!(code.done().await.unwrap().id, phone.id());
    drop((out, back, conn));
    assert_eq!(tablet.enter(card("Tablet"), &text).await, Err(PairError::Expired));
    assert_eq!(phone.enter(card("Phone"), &text).await.map(|c| c.id), Ok(host.id()));
    assert_eq!(phone.enter(card("Phone"), &text).await, Err(PairError::Expired));
}

#[tokio::test(flavor = "multi_thread")]
async fn crowd_of_strangers_does_not_keep_the_owner_out() {
    let (host, phone, stranger) = (device().await, device().await, device().await);
    let id = host.id();
    let mut crowd = JoinSet::new();
    for _ in 0..60 {
        let (link, id) = (stranger.link.clone(), id.clone());
        crowd.spawn(async move { loop { if let Ok(there) = link.connect(&id, SOON).await { there.closed().await; } } });
    }
    let only = |id: &str| id == phone.id();
    let (here, there) = tokio::join!(timeout(SOON, host.accept(&only)), async { sleep(Duration::from_secs(1)).await; phone.connect(&id, SOON).await.unwrap() });
    let here = here.unwrap().unwrap();
    there.send(&1u8).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(1));
}

/// Arrays in arrays, as deep as the message is long.
fn nested(depth: usize) -> Vec<u8> {
    let mut m = vec![0x82, 0xa1, b't', 0xa4, b's', b't', b'o', b'p', 0xa1, b'x'];
    m.extend(std::iter::repeat_n(0x91, depth));
    m.push(0xc0);
    m
}

#[tokio::test(flavor = "multi_thread")]
async fn deep_messages_do_no_harm() {
    let (host, phone) = (device().await, device().await);
    let (conn, here) = rogue(&phone, &host).await;
    let (mut out, _back) = conn.open_bi().await.unwrap();
    for depth in [900, 1100, 1_000_000] {
        let m = nested(depth);
        out.write_all(&(m.len() as u32).to_be_bytes()).await.unwrap();
        out.write_all(&m).await.unwrap();
    }
    out.write_all(&frame(&ToHost::Resume, 100).unwrap()).await.unwrap();
    assert_eq!(timeout(SOON, tokio::spawn(async move { here.receive::<ToHost>().await })).await.unwrap().unwrap(), Some(ToHost::Resume));
}

#[tokio::test(flavor = "multi_thread")]
async fn control_goes_on_when_nobody_reads_the_pictures() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    // While they are read, the pieces grow.
    let reader = tokio::spawn({ let there = there.clone(); async move { while there.receive_picture().await.is_some() {} } });
    for n in 0..60 { here.send_picture(picture(n, 1 << 20)).await.unwrap(); }
    reader.abort();
    let _ = reader.await;
    while timeout(Duration::from_secs(1), here.send_picture(picture(0, 1 << 20))).await.is_ok() {}
    here.send(&5u8).await.unwrap();
    assert_eq!(timeout(Duration::from_secs(3), there.receive::<u8>()).await.unwrap(), Some(5));
}

fn tasks() -> usize { Handle::current().metrics().num_alive_tasks() }

/// Everything that was started for a session goes away with it, also when the other side does not read, does not confirm and does not leave.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_stays_after_a_session() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    drop((there, here));
    sleep(Duration::from_secs(2)).await;
    let before = tasks();
    let mut conns = Vec::new();
    for how in 0..4 {
        for _ in 0..5 {
            let (conn, here) = rogue(&phone, &host).await;
            let mut stream = None;
            if how > 0 {
                let (mut out, back) = conn.open_bi().await.unwrap();
                out.write_all(&[0; 4]).await.unwrap();
                stream = Some((out, back));
            }
            conns.push((conn, stream));
            for n in 0..80u32 {
                if timeout(Duration::from_millis(100), here.send(&"x".repeat(100_000))).await.is_err() { break; }
                here.send_quick(Quick::Pointer { n, x: 0.0, y: 0.0 });
            }
            let _ = timeout(Duration::from_millis(50), here.send_picture(picture(1, 8 << 20))).await;
            let _ = timeout(Duration::from_millis(1), here.receive::<u8>()).await;
            if how == 2 { here.close("removed"); }
            if how == 3 {
                let waiting = tokio::spawn({ let here = here.clone(); async move { here.receive_picture().await } });
                sleep(Duration::from_millis(10)).await;
                waiting.abort();
            }
        }
    }
    for (conn, _) in &conns { timeout(SOON, conn.closed()).await.unwrap(); }
    drop(conns);
    let start = Instant::now();
    while tasks() > before && start.elapsed() < Duration::from_secs(8) { sleep(Duration::from_millis(100)).await; }
    assert!(tasks() <= before, "{} tasks, {before} before", tasks());
}

#[tokio::test(flavor = "multi_thread")]
async fn dead_line_is_noticed_within_five_seconds() {
    let mut all = JoinSet::new();
    for n in 0..20 {
        all.spawn(async move {
            let (phone, host) = (device().await, far_device().await);
            let line = Line::before(&host, Rules::default()).await;
            let (there, here) = connected(&phone, &host).await;
            sleep(Duration::from_millis(2000 + 70 * n)).await;
            line.set(|rules| rules.open = false);
            let start = Instant::now();
            tokio::join!(async { there.closed().await; start.elapsed() }, async { here.closed().await; start.elapsed() })
        });
    }
    let mut times: Vec<Duration> = all.join_all().await.into_iter().flat_map(|(a, b)| [a, b]).collect();
    times.sort_unstable();
    // The rest is for a busy computer.
    assert!(times[times.len() / 2] < Duration::from_millis(4900) && times[times.len() - 1] < Duration::from_secs(6), "{times:.2?}");
}

/// The other side takes nothing in. Nobody waits long, and the end still arrives.
#[tokio::test(flavor = "multi_thread")]
async fn closing_does_not_wait_for_somebody_who_does_not_read() {
    let (host, phone) = (device().await, device().await);
    let (conn, here) = rogue(&phone, &host).await;
    let _held = { let (mut out, back) = conn.open_bi().await.unwrap(); out.write_all(&[0; 4]).await.unwrap(); (out, back) };
    while timeout(Duration::from_millis(200), here.send(&"x".repeat(500_000))).await.is_ok() {}
    let start = Instant::now();
    host.close().await;
    assert!(start.elapsed() < Duration::from_millis(2500), "{:?}", start.elapsed());
    timeout(SOON, conn.closed()).await.unwrap();
}

/// The transport waits three times as long as an answer has taken lately at worst. On a line of changing speed that would be 10 seconds and more.
#[tokio::test(flavor = "multi_thread")]
async fn dead_line_is_noticed_as_soon_when_the_round_trip_has_jumped() {
    let (phone, host) = (device().await, far_device().await);
    let line = Line::before(&host, Rules::default()).await;
    let (there, here) = connected(&phone, &host).await;
    for n in 0..30 {
        line.set(|rules| rules.delay = Duration::from_millis([10, 1000][n / 3 % 2]));
        let _ = (there.send(&1u8).await, here.send(&1u8).await);
        sleep(Duration::from_millis(200)).await;
    }
    line.set(|rules| rules.open = false);
    // What is under way still arrives.
    let start = Instant::now() + Duration::from_secs(1);
    let (there, here) = tokio::join!(async { (there.closed().await, start.elapsed()) }, async { (here.closed().await, start.elapsed()) });
    for (reason, time) in [there, here] { assert!(reason == LOST && time < Duration::from_millis(5500), "{reason} after {time:?}"); }
}
