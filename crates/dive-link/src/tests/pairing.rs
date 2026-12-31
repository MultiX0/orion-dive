use std::{fs, time::Duration};

use dive_proto::{Card, PAIR_ALPN};
use iroh::endpoint::ConnectionError;
use tokio::time::{Instant, sleep, timeout};

use super::{SOON, card, device, key_file};
use crate::{
    CODE_LIFE, Link, Options, PairError,
    pair::{self, Greeting, Keys},
    session::{Reader, Source, frame},
};

#[tokio::test]
async fn two_devices_know_each_other_afterwards() {
    let (host, phone) = (device().await, device().await);
    let mut code = host.invite(card("Desk")).await.unwrap();
    let text = code.code().to_string();
    let (there, here) = tokio::join!(phone.enter(card("Phone"), &text), code.done());
    assert_eq!(there.unwrap(), Card { id: host.id(), ..card("Desk") });
    assert_eq!(here.unwrap(), Card { id: phone.id(), ..card("Phone") });
    let phone_only = |id: &str| id == phone.id();
    let id = host.id();
    let (there, here) = tokio::join!(phone.connect(&id, SOON), timeout(SOON, host.accept(&phone_only)));
    assert_eq!((there.unwrap().peer(), here.unwrap().unwrap().peer()), (&*host.id(), &*phone.id()));
}

#[tokio::test]
async fn code_is_accepted_as_people_and_cameras_give_it() {
    let (host, phone) = (device().await, device().await);
    let mut code = host.invite(card("Desk")).await.unwrap();
    let text = code.code().to_lowercase();
    assert!(phone.enter(card("Phone"), &format!(" {}-{} ", &text[..4], &text[4..])).await.is_ok());
    assert!(code.done().await.is_ok());

    assert_eq!(pair::read("orion-dive://pair/K7QF2MXD").as_deref(), Some("K7QF2MXD"));
    assert_eq!(pair::read("ORION-DIVE://PAIR/k7qf2mxd\n").as_deref(), Some("K7QF2MXD"));
    assert_eq!(pair::read("k7 qf\u{2013}2m xd").as_deref(), Some("K7QF2MXD"));
    for bad in ["", "K7QF2MX", "K7QF2MXDD", "K7QF2MX0", "K7QF2MXI", "K7QF2MX\u{664}", "https://example.org/K7QF2MXD", "orion-dive://pair/", "\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}"] {
        assert_eq!(pair::read(bad), None, "{bad}");
    }
}

#[test]
fn codes_use_the_whole_alphabet() {
    let codes: String = (0..500).map(|_| pair::random().unwrap()).collect();
    let mut letters: Vec<char> = codes.chars().collect();
    letters.sort_unstable();
    letters.dedup();
    assert_eq!((codes.len(), letters.into_iter().collect::<String>().as_str()), (4000, "23456789ABCDEFGHJKLMNPQRSTUVWXYZ"));
}

/// Two versions of this program must find each other, so what follows from a code never changes. The figure comes from OpenSSL:
/// openssl kdf -keylen 64 -kdfopt pass:K7QF2MXD -kdfopt salt:"orion-dive pair 1" -kdfopt iter:2 -kdfopt memcost:19456 -kdfopt lanes:1 ARGON2ID
#[tokio::test]
async fn keys_of_a_code_stay_the_same() {
    let known = "5b95dff919105dc758f994ba77efbadcb022364d3b471ae83485c9a09c27b07e4bdf3cf16d9410d6f800dec3127ad6aee414b7ebaadddc5bb2f81c1cabf3c30c";
    let keys = Keys::of("K7QF2MXD".into()).await.unwrap();
    let all = [keys.pair.to_bytes(), keys.proof].concat();
    assert_eq!(all.iter().map(|byte| format!("{byte:02x}")).collect::<String>(), known);
}

#[tokio::test]
async fn wrong_codes_lead_nowhere_and_do_no_harm() {
    let (host, phone) = (device().await, device().await);
    let mut code = host.invite(card("Desk")).await.unwrap();
    assert_eq!(phone.enter(card("Phone"), "AAAAAAAA").await, Err(PairError::NotFound));
    assert_eq!(phone.enter(card("Phone"), "0000-0000").await, Err(PairError::WrongCode));
    let text = code.code().to_string();
    assert!(phone.enter(card("Phone"), &text).await.is_ok());
    assert!(code.done().await.is_ok());
}

#[tokio::test]
async fn code_ends_with_its_time() {
    let (host, phone) = (device().await, device().await);
    let start = Instant::now();
    let mut code = host.invite_for(card("Desk"), Duration::from_millis(400)).await.unwrap();
    assert_eq!(timeout(SOON, code.done()).await.unwrap(), Err(PairError::Expired));
    assert!(start.elapsed() >= Duration::from_millis(400));
    let text = code.code().to_string();
    assert_eq!(phone.enter(card("Phone"), &text).await, Err(PairError::Expired));
}

#[tokio::test]
async fn dropping_the_invitation_withdraws_the_code() {
    let (host, phone) = (device().await, device().await);
    let code = host.invite(card("Desk")).await.unwrap();
    let text = code.code().to_string();
    drop(code);
    assert_eq!(phone.enter(card("Phone"), &text).await, Err(PairError::Expired));
}

#[tokio::test]
async fn code_works_once() {
    let (host, phone, tablet) = (device().await, device().await, device().await);
    let mut code = host.invite(card("Desk")).await.unwrap();
    let text = code.code().to_string();
    let (one, two) = tokio::join!(phone.enter(card("Phone"), &text), tablet.enter(card("Tablet"), &text));
    let used_by = code.done().await.unwrap().name;
    match used_by.as_str() {
        "Phone" => assert!(one.is_ok() && two == Err(PairError::Expired)),
        "Tablet" => assert!(two.is_ok() && one == Err(PairError::Expired)),
        other => panic!("used by {other}"),
    }
    for again in [&phone, &tablet] { assert_eq!(again.enter(card("Again"), &text).await, Err(PairError::Expired)); }
    assert_eq!(code.done().await.unwrap().name, used_by);
}

/// Sends a greeting to somebody who shows a code, without the checks of `enter`. Tells what the host said.
async fn greet(guest: &Link, code: &str, greeting: &Greeting) -> String {
    let host = Keys::of(code.into()).await.unwrap().pair.public();
    let net = &guest.inner.net;
    let conn = net.endpoint.connect(net.address(host), PAIR_ALPN).await.unwrap();
    let (mut out, back) = conn.open_bi().await.unwrap();
    out.write_all(&frame(greeting, 4096).unwrap()).await.unwrap();
    if let Ok(Some(_)) = Reader::new(Source::Stream(back)).next(4, 4096).await { return "welcome".into(); }
    match conn.closed().await { ConnectionError::ApplicationClosed(end) => String::from_utf8_lossy(&end.reason).into_owned(), other => other.to_string() }
}

#[tokio::test]
async fn the_public_key_of_a_code_is_not_enough() {
    let (host, phone, thief) = (device().await, device().await, device().await);
    let mut code = host.invite(card("Desk")).await.unwrap();
    let text = code.code().to_string();
    let (keys, pair_id) = (Keys::of(text.clone()).await.unwrap(), Keys::of(text.clone()).await.unwrap().pair.public());
    let id_of = |link: &Link| link.inner.net.endpoint.id();

    let guess = Greeting { card: Card { id: thief.id(), ..card("Thief") }, proof: [7; 32] };
    assert_eq!(greet(&thief, &text, &guess).await, "wrong code");
    // The proof of somebody else, taken over by a device with another key.
    let stolen = Greeting { card: Card { id: phone.id(), ..card("Phone") }, proof: keys.proof("controller", id_of(&phone), pair_id).into() };
    assert_eq!(greet(&thief, &text, &stolen).await, "wrong code");

    // Two wrong ones leave the code as it is.
    assert!(phone.enter(card("Phone"), &text).await.is_ok());
    assert_eq!(code.done().await.unwrap().id, phone.id());
}

#[tokio::test]
async fn three_wrong_proofs_end_the_code() {
    let (host, phone, thief) = (device().await, device().await, device().await);
    let mut code = host.invite(card("Desk")).await.unwrap();
    let text = code.code().to_string();
    let keys = Keys::of(text.clone()).await.unwrap();
    let id = thief.inner.net.endpoint.id();
    // The right key, but the proof of the other role.
    let guess = Greeting { card: Card { id: thief.id(), ..card("Thief") }, proof: keys.proof("host", id, keys.pair.public()).into() };
    for _ in 0..3 { assert_eq!(greet(&thief, &text, &guess).await, "wrong code"); }
    assert_eq!(timeout(SOON, code.done()).await.unwrap(), Err(PairError::Expired));
    assert_eq!(phone.enter(card("Phone"), &text).await, Err(PairError::Expired));
}

#[tokio::test]
async fn somebody_silent_does_not_hold_up_the_pairing() {
    let (host, phone, silent) = (device().await, device().await, device().await);
    let mut code = host.invite(card("Desk")).await.unwrap();
    let text = code.code().to_string();
    let net = &silent.inner.net;
    let pair_id = Keys::of(text.clone()).await.unwrap().pair.public();
    let mut held = Vec::new();
    for _ in 0..4 { held.push(net.endpoint.connect(net.address(pair_id), PAIR_ALPN).await.unwrap()); }
    let start = Instant::now();
    assert!(phone.enter(card("Phone"), &text).await.is_ok());
    assert!(code.done().await.is_ok());
    assert!(start.elapsed() < pair::TALK, "{:?}", start.elapsed());
}

#[tokio::test]
async fn pairing_door_accepts_nothing_but_pairing() {
    let (host, phone) = (device().await, device().await);
    let code = host.invite(card("Desk")).await.unwrap();
    let pair_id = Keys::of(code.code().into()).await.unwrap().pair.public();
    assert!(phone.connect(&pair_id.to_string(), Duration::from_millis(700)).await.is_err());
}

#[tokio::test]
async fn closing_the_link_withdraws_the_code() {
    let host = device().await;
    let mut code = host.invite(card("Desk")).await.unwrap();
    host.close().await;
    assert_eq!(timeout(SOON, code.done()).await.unwrap(), Err(PairError::Expired));
    assert!(host.accept(&|_| true).await.is_none());
}

#[tokio::test]
async fn key_is_made_once_and_only_for_the_user() {
    let file = key_file();
    let start = || Link::start(Options { key_file: file.clone(), local_only: true });
    let id = start().await.unwrap().id();
    assert_eq!(fs::read(&file).unwrap().len(), 32);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = || fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(), 0o600);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(start().await.unwrap().id(), id);
        assert_eq!(mode(), 0o600);
    }
    assert_eq!(start().await.unwrap().id(), id);
    fs::write(&file, b"half a key").unwrap();
    assert!(start().await.is_err());
    assert_eq!(fs::read(&file).unwrap(), b"half a key");
    fs::remove_file(&file).unwrap();
}

#[tokio::test]
async fn first_connection_finds_the_device_in_the_list() {
    let (host, phone) = (device().await, device().await);
    let mut code = host.invite_for(card("Desk"), CODE_LIFE).await.unwrap();
    let text = code.code().to_string();
    let host_side = async {
        // The list of the host is written to a file before the next connection is asked for.
        let known = code.done().await.unwrap().id;
        sleep(Duration::from_millis(50)).await;
        let only = |id: &str| id == known;
        timeout(SOON, host.accept(&only)).await.unwrap().unwrap()
    };
    let phone_side = async {
        let host = phone.enter(card("Phone"), &text).await.unwrap();
        phone.connect(&host.id, SOON).await.unwrap()
    };
    let (here, there) = tokio::join!(host_side, phone_side);
    there.send(&1u8).await.unwrap();
    assert_eq!(here.receive::<u8>().await, Some(1));
}
