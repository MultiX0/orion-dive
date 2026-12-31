use std::{sync::{Arc, atomic::{AtomicUsize, Ordering}}, time::Duration};

use dive_proto::{ALPN, MAX_MESSAGE, Quick, ToController, ToHost};
use iroh::endpoint::Connection;
use serde::{Deserialize, Serialize};
use tokio::{net::UdpSocket, task::JoinSet, time::{Instant, sleep, timeout}};

use super::{Device, SOON, connected, device, far_device, line::{Line, Rules}};
use crate::{LOST, Link, Packet, REFUSED, net};

/// A message of any size that shows damage.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Parcel { from: u32, n: u32, filling: String }

fn parcel(from: u32, n: u32, size: usize) -> Parcel { Parcel { from, n, filling: char::from(b'a' + (n % 26) as u8).to_string().repeat(size) } }

fn picture(n: u32, size: usize) -> Packet { Packet { n, key: n % 30 == 0, w: 1920, h: 1200, data: (0..size).map(|i| (i as u32 ^ n) as u8).collect() } }

/// A paired device that does not keep to the rules.
async fn rogue(link: &Link, host: &Link) -> Connection {
    let net = &link.inner.net;
    net.endpoint.connect(net.address(host.inner.net.endpoint.id()), ALPN).await.unwrap()
}

#[tokio::test]
async fn messages_go_both_ways_whoever_speaks_first() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    let say = ToController::Say { id: 1, text: "Hello".into(), end: true };
    here.send(&say).await.unwrap();
    assert_eq!(timeout(SOON, there.receive::<ToController>()).await.unwrap(), Some(say));
    let ask = ToHost::Ask { id: 2, text: "Open the browser".into(), early: false };
    there.send(&ask).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<ToHost>()).await.unwrap(), Some(ask));
}

#[tokio::test]
async fn unreadable_messages_are_skipped() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    there.send(&"not a map").await.unwrap();
    there.send(&parcel(1, 2, 3)).await.unwrap();
    there.send(&ToHost::Stop).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<ToHost>()).await.unwrap(), Some(ToHost::Stop));
}

#[tokio::test(flavor = "multi_thread")]
async fn many_senders_never_mix_and_keep_their_order() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    let sizes = [0, 1, 30, 1000, 70_000, 300_000];
    for from in 0..8 {
        let there = there.clone();
        tokio::spawn(async move { for n in 0..60 { there.send(&parcel(from, n, sizes[((from + n) % 6) as usize])).await.unwrap(); } });
    }
    let mut next = [0; 8];
    for _ in 0..8 * 60 {
        let got: Parcel = timeout(SOON, here.receive()).await.unwrap().unwrap();
        assert_eq!(got.n, next[got.from as usize]);
        assert_eq!(got, parcel(got.from, got.n, sizes[((got.from + got.n) % 6) as usize]));
        next[got.from as usize] += 1;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn several_tasks_share_the_receiving() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    let sum = Arc::new(AtomicUsize::new(0));
    let mut tasks = JoinSet::new();
    for _ in 0..4 {
        let (here, sum) = (here.clone(), sum.clone());
        tasks.spawn(async move { while let Some(n) = here.receive::<usize>().await { sum.fetch_add(n, Ordering::Relaxed); } });
    }
    for n in 1..=1000 { there.send(&n).await.unwrap(); }
    there.close("done");
    timeout(SOON, tasks.join_all()).await.unwrap();
    assert_eq!(sum.load(Ordering::Relaxed), 500_500);
}

#[tokio::test]
async fn giving_up_on_a_message_loses_nothing() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    tokio::spawn(async move { for n in 0..40 { there.send(&parcel(0, n, 200_000)).await.unwrap(); sleep(Duration::from_millis(3)).await; } sleep(SOON).await; });
    let (mut next, mut given_up) = (0, 0);
    while next < 40 {
        match timeout(Duration::from_micros(500), here.receive::<Parcel>()).await {
            Ok(got) => { assert_eq!(got.unwrap(), parcel(0, next, 200_000)); next += 1; }
            Err(_) => given_up += 1,
        }
    }
    assert!(given_up > 5, "{given_up}");
}

#[tokio::test]
async fn message_of_one_mebibyte_is_the_longest() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    // A string of this size has five bytes in front.
    let longest = "x".repeat(MAX_MESSAGE - 5);
    assert!(there.send(&format!("{longest}x")).await.is_err());
    there.send(&longest).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<String>()).await.unwrap().map(|s| s.len()), Some(longest.len()));
}

#[tokio::test]
async fn too_long_message_from_outside_ends_the_connection() {
    let (host, phone) = (device().await, device().await);
    let everybody = |_: &str| true;
    let (conn, here) = tokio::join!(rogue(&phone, &host), host.accept(&everybody));
    let here = here.unwrap();
    let (mut out, _back) = conn.open_bi().await.unwrap();
    out.write_all(&(MAX_MESSAGE as u32 + 1).to_be_bytes()).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<ToHost>()).await.unwrap(), None);
    assert_eq!(timeout(SOON, here.closed()).await.unwrap(), "a message was too long");
}

#[tokio::test]
async fn too_long_picture_from_outside_ends_the_connection() {
    let (host, phone) = (device().await, device().await);
    let everybody = |_: &str| true;
    let (conn, here) = tokio::join!(rogue(&phone, &host), host.accept(&everybody));
    let here = here.unwrap();
    let mut out = conn.open_uni().await.unwrap();
    let mut head = [0; 13];
    head[9..].copy_from_slice(&((8 << 20) + 1u32).to_be_bytes());
    out.write_all(&head).await.unwrap();
    assert_eq!(timeout(SOON, here.receive_picture()).await.unwrap(), None);
    assert_eq!(timeout(SOON, here.closed()).await.unwrap(), "a message was too long");
}

#[tokio::test]
async fn pictures_of_every_size_arrive_whole() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    assert!(here.send_picture(picture(0, (8 << 20) + 1)).await.is_err());
    let sizes = [1, 3 << 20, 40_000, 8 << 20, 2];
    let sender = tokio::spawn(async move { for (n, size) in sizes.into_iter().enumerate() { here.send_picture(picture(n as u32, size)).await.unwrap(); } here });
    for (n, size) in sizes.into_iter().enumerate() {
        let got = timeout(SOON, there.receive_picture()).await.unwrap().unwrap();
        assert!(got == picture(n as u32, size), "picture {n}");
    }
    drop(sender);
}

#[tokio::test]
async fn sender_that_gives_up_leaves_the_pictures_whole() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    let sender = tokio::spawn(async move {
        for n in 0..60 { let _ = timeout(Duration::from_micros(200), here.send_picture(picture(n, 500_000))).await; }
        here.send_picture(picture(1000, 1)).await.unwrap();
        here
    });
    let mut last = None;
    loop {
        let got = timeout(SOON, there.receive_picture()).await.unwrap().unwrap();
        assert!(last.is_none_or(|last| got.n > last));
        last = Some(got.n);
        if got.n == 1000 { break; }
        assert!(got == picture(got.n, 500_000), "picture {}", got.n);
    }
    drop(sender);
}

#[tokio::test]
async fn control_messages_overtake_pictures() {
    let (phone, host) = (device().await, far_device().await);
    let _line = Line::before(&host, Rules { rate: 500_000, delay: Duration::from_millis(10), ..Rules::default() }).await;
    let (there, here) = connected(&phone, &host).await;
    let pictures = here.clone();
    tokio::spawn(async move { while pictures.send_picture(picture(0, 1 << 20)).await.is_ok() {} });
    tokio::spawn({ let there = there.clone(); async move { while there.receive_picture().await.is_some() {} } });
    sleep(Duration::from_millis(500)).await;
    let start = Instant::now();
    here.send(&1u8).await.unwrap();
    assert_eq!(timeout(SOON, there.receive::<u8>()).await.unwrap(), Some(1));
    // A megabyte takes two seconds here.
    assert!(start.elapsed() < Duration::from_millis(600), "{:?}", start.elapsed());
}

/// Networks of phones keep up to seconds of data in front of their narrowest place. Without care all of it is filled with old pictures.
#[tokio::test]
async fn slow_line_shows_the_present() {
    let (phone, host) = (device().await, far_device().await);
    let _line = Line::before(&host, Rules { rate: 250_000, delay: Duration::from_millis(30), room: 600_000, ..Rules::default() }).await;
    let (there, here) = connected(&phone, &host).await;
    let start = Instant::now();
    tokio::spawn(async move {
        loop {
            let made = start.elapsed().as_millis() as u32;
            if here.send_picture(Packet { n: made, ..picture(0, 15_000) }).await.is_err() { break; }
            sleep(Duration::from_millis(20)).await;
        }
    });
    let mut ages = Vec::new();
    while start.elapsed() < Duration::from_secs(7) {
        let made = timeout(SOON, there.receive_picture()).await.unwrap().unwrap().n;
        if start.elapsed() > Duration::from_secs(3) { ages.push(start.elapsed().as_millis() as u32 - made); }
    }
    ages.sort_unstable();
    // With all the room full they would be 2.4 s old, on a quiet computer about 0.2 s. The narrow limits are in pace.rs, where no other work disturbs.
    assert!(ages.len() > 3 && ages[ages.len() / 2] < 1500, "{ages:?}");
}

#[tokio::test]
async fn newest_quick_message_wins() {
    let (host, phone) = (device().await, device().await);
    let everybody = |_: &str| true;
    let (conn, here) = tokio::join!(rogue(&phone, &host), host.accept(&everybody));
    let here = here.unwrap();
    let at = |n: u32| Quick::Move { n, x: 0.5, y: n as f32 };
    let send = |message: Quick| conn.send_datagram(rmp_serde::to_vec_named(&message).unwrap().into()).unwrap();
    conn.send_datagram(b"rubbish".to_vec().into()).unwrap();
    for n in [100, 102, 101, 102, 103] { send(at(n)); }
    for n in [100, 102, 103] { assert_eq!(timeout(SOON, here.receive_quick()).await.unwrap(), Some(at(n))); }
    // The other kind has its own count, and a new count may start low.
    send(Quick::Pointer { n: 1, x: 0.0, y: 0.0 });
    send(at(1));
    assert_eq!(timeout(SOON, here.receive_quick()).await.unwrap(), Some(Quick::Pointer { n: 1, x: 0.0, y: 0.0 }));
    assert_eq!(timeout(SOON, here.receive_quick()).await.unwrap(), Some(at(1)));
}

#[tokio::test]
async fn flood_of_quick_messages_ends_with_the_newest() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    for n in 0..5000 { there.send_quick(Quick::Move { n, x: 0.1, y: 0.2 }); }
    let mut got = 0;
    let last = loop {
        got += 1;
        match timeout(SOON, here.receive_quick()).await.unwrap().unwrap() { Quick::Move { n: 4999, .. } => break got, _ => continue }
    };
    assert!(last < 5000, "nothing was dropped");
}

#[tokio::test]
async fn closing_tells_the_reason_after_the_last_message() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    for n in 0..50u32 { here.send(&n).await.unwrap(); }
    here.close("removed");
    here.close("too late");
    assert_eq!(here.closed().await, "removed");
    assert_eq!(here.receive::<ToHost>().await, None);
    assert!(here.send(&1u8).await.is_err());
    assert!(here.send_picture(picture(1, 1)).await.is_err());
    here.send_quick(Quick::Move { n: 1, x: 0.0, y: 0.0 });
    for n in 0..50 { assert_eq!(timeout(SOON, there.receive::<u32>()).await.unwrap(), Some(n)); }
    assert_eq!(timeout(SOON, there.receive::<u32>()).await.unwrap(), None);
    assert_eq!(timeout(SOON, there.closed()).await.unwrap(), "removed");
    assert_eq!((there.receive_picture().await, there.receive_quick().await), (None, None));
}

#[tokio::test]
async fn closed_side_takes_nothing_in_any_more() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    there.send(&1u8).await.unwrap();
    there.send(&2u8).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(1));
    let waiting = tokio::spawn({ let here = here.clone(); async move { here.receive_picture().await } });
    sleep(Duration::from_millis(50)).await;
    here.close("removed");
    assert_eq!(here.receive::<u8>().await, None);
    assert_eq!(timeout(Duration::from_millis(100), waiting).await.unwrap().unwrap(), None);
}

#[tokio::test]
async fn dropping_the_last_clone_ends_the_connection() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    let clone = there.clone();
    drop(there);
    clone.send(&7u8).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(7));
    drop(clone);
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), None);
    assert_eq!(timeout(SOON, here.closed()).await.unwrap(), "closed");
}

#[tokio::test]
async fn closing_the_link_ends_its_sessions() {
    let (host, phone) = (device().await, device().await);
    let (there, here) = connected(&phone, &host).await;
    let (other, second) = connected(&phone, &host).await;
    let start = Instant::now();
    here.send(&5u8).await.unwrap();
    second.close("removed");
    host.close().await;
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
    assert_eq!(timeout(SOON, there.receive::<u8>()).await.unwrap(), Some(5));
    assert_eq!((timeout(SOON, there.closed()).await.unwrap(), here.closed().await), ("closed".into(), "closed".into()));
    assert_eq!((timeout(SOON, other.closed()).await.unwrap(), second.closed().await), ("removed".into(), "removed".into()));
    assert!(here.send(&6u8).await.is_err());
    assert!(phone.connect(&host.id(), Duration::from_millis(500)).await.is_err());
    assert!(host.connect(&phone.id(), SOON).await.is_err());
}

#[tokio::test]
async fn unknown_device_is_refused_and_others_are_let_in() {
    let (host, phone, stranger) = (device().await, device().await, device().await);
    let id = host.id();
    let known = |id: &str| id == phone.id();
    let host_side = timeout(SOON, host.accept(&known));
    let strange = async {
        for _ in 0..20 {
            let there = stranger.connect(&id, SOON).await.unwrap();
            let _ = there.send(&ToHost::Stop).await;
            assert_eq!(there.receive::<ToController>().await, None);
            assert_eq!(timeout(SOON, there.closed()).await.unwrap(), REFUSED);
        }
        phone.connect(&id, SOON).await.unwrap()
    };
    let (here, there) = tokio::join!(host_side, strange);
    let here = here.unwrap().unwrap();
    assert_eq!(here.peer(), phone.id());
    there.send(&3u8).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(3));
}

#[tokio::test]
async fn silent_devices_do_not_hold_up_the_others() {
    let (host, phone) = (far_device().await, device().await);
    let id = host.id();
    // One that stops in the middle of the greeting: its first packets get through and nothing comes back.
    let line = Line::before(&host, Rules { delay: Duration::from_millis(100), ..Rules::default() }).await;
    let stuck: Vec<Device> = vec![device().await, device().await];
    let everybody = |id: &str| id == phone.id() || id == stuck[0].id();
    let first = tokio::spawn({ let (link, id) = (stuck[0].link.clone(), id.clone()); async move { link.connect(&id, SOON).await } });
    sleep(Duration::from_millis(150)).await;
    line.set(|rules| rules.open = false);
    sleep(Duration::from_millis(150)).await;
    line.set(|rules| rules.open = true);
    let start = Instant::now();
    let (there, here) = tokio::join!(phone.connect(&id, SOON), async {
        loop {
            let here = timeout(SOON, host.accept(&everybody)).await.unwrap().unwrap();
            if here.peer() == phone.id() { break here; }
        }
    });
    assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    there.unwrap().send(&1u8).await.unwrap();
    let _ = here;
    first.abort();
}

#[tokio::test]
async fn a_device_that_says_nothing_is_a_session_like_others() {
    let (host, phone, silent) = (device().await, device().await, device().await);
    let everybody = |_: &str| true;
    let (_conn, quiet) = tokio::join!(rogue(&silent, &host), host.accept(&everybody));
    let quiet = quiet.unwrap();
    let (there, here) = connected(&phone, &host).await;
    there.send(&1u8).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(1));
    assert!(timeout(Duration::from_millis(200), quiet.receive::<u8>()).await.is_err());
    // It has opened no channel, so there is nothing to wait for.
    quiet.close("silent");
    assert_eq!(quiet.receive::<u8>().await, None);
}

#[tokio::test]
async fn connect_waits_for_a_host_that_is_starting() {
    let (host, phone) = (device().await, device().await);
    let id = host.id();
    let everybody = |_: &str| true;
    let (there, here) = tokio::join!(phone.connect(&id, SOON), async {
        sleep(Duration::from_millis(800)).await;
        timeout(SOON, host.accept(&everybody)).await.unwrap().unwrap()
    });
    there.unwrap().send(&1u8).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(1));
}

#[tokio::test]
async fn connect_gives_up_in_time() {
    let phone = device().await;
    let nobody = iroh::SecretKey::generate().public();
    let patience = Duration::from_millis(700);
    let in_time = |start: Instant| start.elapsed() < patience + Duration::from_millis(400);

    let start = Instant::now();
    assert!(phone.connect(&nobody.to_string(), patience).await.is_err());
    assert!(in_time(start), "{:?}", start.elapsed());

    // An address where nobody answers.
    let deaf = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    net::leave(nobody, deaf.local_addr().unwrap()).unwrap();
    let start = Instant::now();
    assert!(phone.connect(&nobody.to_string(), patience).await.is_err());
    assert!(in_time(start), "{:?}", start.elapsed());
    net::forget(nobody);

    for bad in ["", "somebody", "00", &"z".repeat(64), &phone.id()] { assert!(phone.connect(bad, SOON).await.is_err(), "{bad}"); }
}

#[tokio::test]
async fn dead_line_is_noticed_on_both_sides() {
    let (phone, host) = (device().await, far_device().await);
    let line = Line::before(&host, Rules::default()).await;
    let (there, here) = connected(&phone, &host).await;
    // Quiet for longer than a line may be silent: nothing happens.
    assert!(timeout(Duration::from_secs(7), there.closed()).await.is_err());
    line.set(|rules| rules.open = false);
    let start = Instant::now();
    let after = |end: String| (end, start.elapsed());
    let (there, here) = tokio::join!(async { after(there.closed().await) }, async { after(here.closed().await) });
    println!("noticed after {:.1?} and {:.1?}", there.1, here.1);
    for (reason, time) in [there, here] {
        assert_eq!(reason, LOST);
        assert!(time > Duration::from_secs(3) && time < Duration::from_secs(7), "{time:?}");
    }
}

#[tokio::test]
async fn short_break_and_new_address_do_not_end_the_session() {
    let (phone, host) = (device().await, far_device().await);
    let line = Line::before(&host, Rules { delay: Duration::from_millis(5), ..Rules::default() }).await;
    let (there, here) = connected(&phone, &host).await;
    there.send(&1u8).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(1));

    line.set(|rules| rules.open = false);
    there.send(&2u8).await.unwrap();
    sleep(Duration::from_millis(1500)).await;
    line.set(|rules| rules.open = true);
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(2));

    line.move_controllers();
    there.send(&3u8).await.unwrap();
    assert_eq!(timeout(SOON, here.receive::<u8>()).await.unwrap(), Some(3));
    here.send(&4u8).await.unwrap();
    assert_eq!(timeout(SOON, there.receive::<u8>()).await.unwrap(), Some(4));
}

#[tokio::test]
async fn path_tells_the_way_and_the_round_trip() {
    let (phone, host) = (device().await, far_device().await);
    let line = Line::before(&host, Rules { delay: Duration::from_millis(20), ..Rules::default() }).await;
    let (there, here) = connected(&phone, &host).await;
    for session in [&there, &here] {
        let path = *session.path().borrow();
        assert!(path.direct && path.round_trip_ms >= 40, "{path:?}");
    }
    let mut path = there.path();
    let mut moves = tokio::time::interval(Duration::from_millis(20));
    let mut goes_to = async |range: std::ops::Range<u32>| {
        let start = Instant::now();
        while !range.contains(&path.borrow_and_update().round_trip_ms) {
            assert!(start.elapsed() < SOON, "{:?}", *path.borrow());
            tokio::select! { _ = path.changed() => {} _ = moves.tick() => there.send_quick(Quick::Move { n: 0, x: 0.0, y: 0.0 }) }
        }
    };
    goes_to(40..150).await;
    line.set(|rules| rules.delay = Duration::from_millis(100));
    goes_to(190..1000).await;
}
