//! Two devices over the real network: how long pairing and connecting take, and what the line carries.
//!
//!     cargo run --release -p dive-link --example line -- host
//!     cargo run --release -p dive-link --example line -- controller K7QF-2MXD
//!
//! With ORION_DIVE_RELAY_ONLY=1 on one of the sides everything goes through a relay.

use std::{env, fs, path::PathBuf, process, time::{Duration, Instant}};

use anyhow::{Context, Result, bail};
use dive_link::{Link, Options, Packet, Session};
use dive_proto::Card;
use serde::{Deserialize, Serialize};
use tokio::time::{sleep, timeout};

const PATIENCE: Duration = Duration::from_secs(20);
/// How long pictures of one size are sent.
const FILM: Duration = Duration::from_secs(5);

#[derive(Serialize, Deserialize)]
enum Ask { Echo(u32), Pictures(usize) }

/// A key for this run only.
struct Key(PathBuf);

impl Drop for Key {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}

#[tokio::main]
async fn main() -> Result<()> {
    let key = Key(env::temp_dir().join(format!("orion-dive-line-{}.key", process::id())));
    let args: Vec<String> = env::args().skip(1).collect();
    let start = Instant::now();
    let link = Link::start(Options { key_file: key.0.clone(), local_only: false }).await?;
    println!("started in {}", ms(start.elapsed()));
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["host"] => host(&link).await?,
        ["controller", code] => controller(&link, code).await?,
        _ => bail!("line host, or line controller CODE"),
    }
    link.close().await;
    Ok(())
}

fn ms(time: Duration) -> String { format!("{:.1} ms", time.as_secs_f64() * 1000.0) }

fn card(name: &str) -> Card { Card { id: String::new(), name: name.into(), os: env::consts::OS.into() } }

async fn host(link: &Link) -> Result<()> {
    let start = Instant::now();
    let mut invitation = link.invite(card("host")).await?;
    let code = invitation.code();
    println!("code {}-{}, valid after {}", &code[..4], &code[4..], ms(start.elapsed()));
    let guest = invitation.done().await?;
    println!("paired with the {}", guest.name);
    let allowed = |id: &str| id == guest.id;
    let session = timeout(PATIENCE, link.accept(&allowed)).await?.context("the link is closed")?;
    let film = session.clone();
    let (ask, mut asked) = tokio::sync::mpsc::channel(1);
    let projector = tokio::spawn(async move {
        while let Some(size) = asked.recv().await {
            let (end, mut n) = (Instant::now() + FILM, 0);
            while Instant::now() < end { film.send_picture(Packet { n, key: true, w: 0, h: 0, data: vec![0; size] }).await?; n += 1; }
            // An empty one is the last.
            film.send_picture(Packet { n, key: true, w: 0, h: 0, data: Vec::new() }).await?;
        }
        anyhow::Ok(())
    });
    while let Some(message) = session.receive().await {
        match message { Ask::Echo(n) => session.send(&n).await?, Ask::Pictures(size) => ask.send(size).await? }
    }
    projector.abort();
    println!("ended: {}", session.closed().await);
    Ok(())
}

async fn controller(link: &Link, code: &str) -> Result<()> {
    let start = Instant::now();
    let host = link.enter(card("controller"), code).await?;
    println!("paired with the {} in {}", host.name, ms(start.elapsed()));
    let start = Instant::now();
    let session = link.connect(&host.id, PATIENCE).await?;
    println!("connected in {}", ms(start.elapsed()));
    echo(&session).await?;
    println!("first answer after {}, {}", ms(start.elapsed()), way(&session));
    // The direct way is often found a moment later.
    let mut path = session.path();
    match timeout(Duration::from_secs(10), path.wait_for(|p| p.direct)).await {
        Ok(_) => println!("direct after {}", ms(start.elapsed())),
        Err(_) => println!("stays on the relay"),
    }
    echoes(&session, "quiet line", Duration::from_secs(3)).await?;
    for size in [10_000, 100_000, 1_000_000] {
        session.send(&Ask::Pictures(size)).await?;
        let start = Instant::now();
        let film = async {
            let mut count = 0;
            while !session.receive_picture().await.context("the connection is over")?.data.is_empty() { count += 1; }
            let time = start.elapsed().as_secs_f64();
            println!("pictures of {size} bytes: {:.1} per second, {:.1} Mbit/s, {}", count as f64 / time, (count * size * 8) as f64 / time / 1e6, way(&session));
            anyhow::Ok(())
        };
        let (film, echoes) = tokio::join!(film, echoes(&session, "with pictures", FILM));
        film.and(echoes)?;
    }
    session.close("measured");
    Ok(())
}

fn way(session: &Session) -> String {
    let path = *session.path().borrow();
    format!("{}, round trip {} ms", if path.direct { "direct" } else { "relay" }, path.round_trip_ms)
}

async fn echo(session: &Session) -> Result<Duration> {
    let start = Instant::now();
    session.send(&Ask::Echo(1)).await?;
    session.receive::<u32>().await.context("the connection is over")?;
    Ok(start.elapsed())
}

async fn echoes(session: &Session, when: &str, time: Duration) -> Result<()> {
    let (mut all, start) = (Vec::new(), Instant::now());
    while start.elapsed() < time {
        all.push(echo(session).await?);
        sleep(Duration::from_millis(50)).await;
    }
    all.sort_unstable();
    println!("control message there and back, {when}: median {}, longest {}", ms(all[all.len() / 2]), ms(all[all.len() - 1]));
    Ok(())
}
