//! Both devices in one process, without the internet.

mod attacks;
mod line;
mod measure;
mod pace;
mod pairing;
mod sessions;

use std::{
    net::{IpAddr, Ipv6Addr},
    ops::Deref,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use dive_proto::Card;
use tokio::time::timeout;

use crate::{Link, Options, Session, net::HERE};

/// Long enough for a busy computer. Nothing should ever wait this long.
const SOON: Duration = Duration::from_secs(20);

/// A device with its own key file, which goes away with it.
struct Device { link: Link, file: PathBuf }

impl Deref for Device {
    type Target = Link;
    fn deref(&self) -> &Link { &self.link }
}

impl Drop for Device {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.file); }
}

fn key_file() -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!("dive-link-{}-{}.key", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)))
}

async fn device() -> Device { device_at(HERE).await }

/// On the address where only a `line::Line` reaches it.
async fn far_device() -> Device { device_at(IpAddr::V6(Ipv6Addr::LOCALHOST)).await }

async fn device_at(here: IpAddr) -> Device {
    let file = key_file();
    Device { link: Link::start_at(Options { key_file: file.clone(), local_only: true }, here).await.unwrap(), file }
}

fn card(name: &str) -> Card { Card { id: String::new(), name: name.into(), os: "linux".into() } }

/// The controller's end and the host's end of a new connection.
async fn connected(controller: &Link, host: &Link) -> (Session, Session) {
    let id = host.id();
    let everybody = |_: &str| true;
    let (there, here) = tokio::join!(controller.connect(&id, SOON), timeout(SOON, host.accept(&everybody)));
    (there.unwrap(), here.unwrap().unwrap())
}
