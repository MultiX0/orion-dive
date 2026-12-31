//! Puts the parts together and speaks with the interface in JSON. See docs/CORE.md.

mod guide;
mod hands;
mod host;
mod keys;
mod local;
mod pictures;
mod store;
#[cfg(test)]
mod tests;
mod words;

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use dive_link::{Link, Options};
use serde::Deserialize;
use serde_json::Value;
use tokio::{runtime::{Builder, Runtime}, sync::mpsc::{UnboundedSender, unbounded_channel}};

pub use pictures::Reader;

/// Receives every event as JSON text. Called from many threads.
pub type Sink = Arc<dyn Fn(String) + Send + Sync>;

#[derive(Deserialize)]
struct Start { data_dir: PathBuf, name: String, os: String }

/// The window and the program in the background come from the same package, except right after an update.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What a window needs: the other devices, the voice, the live picture.
pub struct Core { runtime: Option<Runtime>, to: UnboundedSender<guide::In>, pictures: Arc<pictures::Pictures> }

impl Core {
    /// `start` is the `start` command from docs/CORE.md.
    pub fn start(start: &str, out: Sink) -> Result<Self> {
        let start: Start = serde_json::from_str(start).context("the start command cannot be read")?;
        let store = store::Store::open(start.data_dir)?;
        let runtime = Builder::new_multi_thread().worker_threads(3).thread_name("orion-dive").enable_all().build()?;
        let (to, inbox) = unbounded_channel();
        let pictures = Arc::new(pictures::Pictures::default());
        runtime.spawn(guide::run(store, start.name, start.os, out, pictures.clone(), to.clone(), inbox));
        Ok(Self { runtime: Some(runtime), to, pictures })
    }

    /// Another window has taken the place of the old one, for example after a hot restart. Everything is told again.
    pub fn again(&self, out: Sink) { let _ = self.to.send(guide::In::Again(out)); }

    pub fn send(&self, command: &str) { if let Ok(c) = serde_json::from_str::<Value>(command) { let _ = self.to.send(guide::In::Command(c)); } }

    pub fn pictures(&self) -> Reader { self.pictures.reader() }
}

impl Drop for Core {
    fn drop(&mut self) {
        let (done, over) = std::sync::mpsc::channel();
        let _ = self.to.send(guide::In::End(done));
        // Long enough to say goodbye to the other device. Whatever still runs afterwards is dropped where it stands.
        let _ = over.recv_timeout(Duration::from_millis(600));
        if let Some(r) = self.runtime.take() { r.shutdown_timeout(Duration::from_millis(100)); }
    }
}

/// Lets this computer be controlled, without a window. Returns when that was switched off, or at once when it runs already.
pub async fn serve(data_dir: PathBuf) -> Result<()> {
    let store = store::Store::open(data_dir)?;
    let server = local::Server::open(store.dir()).await?;
    end_when_broken(store::Store::open(store.dir())?);
    let (to, inbox) = unbounded_channel();
    let windows = tokio::spawn(server.run(to.clone()));
    let quit = to.clone();
    tokio::spawn(async move { told_to_end().await; let _ = quit.send(host::In::Quit); });
    host::run(store, None, to, inbox).await;
    windows.abort();
    // The last words are still on their way.
    tokio::time::sleep(Duration::from_millis(200)).await;
    Ok(())
}

/// Nobody notices when a single part of the program has broken down, and the computer stays out of reach. So the whole program ends then. It
/// is started again, and the devices come back by themselves.
fn end_when_broken(store: store::Store) {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |why| {
        usual(why);
        store.note("", "broken", serde_json::json!({ "why": why.to_string() }));
        std::process::exit(101);
    }));
}

/// Waits until the system or a person at the terminal ends this program.
pub async fn told_to_end() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Sends one command to the background program and hands out what it says until `more` returns false. Starts it when the command needs it.
pub async fn tell_background(data_dir: PathBuf, command: Value, mut more: impl FnMut(Option<Value>) -> bool) -> Result<()> {
    let (to, mut news) = unbounded_channel();
    let client = local::Client::start(store::Store::open(data_dir)?.dir().into(), move |v| { let _ = to.send(v.ok()); });
    client.send(command);
    while let Some(v) = news.recv().await { if !more(v) { break; } }
    Ok(())
}

/// What this computer remembers, for a program that carries out requests without the one in the background. Both can work with it at the same time.
pub fn memory(data_dir: PathBuf) -> Result<Arc<dive_brain::Memory>> { Ok(Arc::new(host::memory(&store::Store::open(data_dir)?))) }

/// The folder that the window uses as well.
pub fn data_dir() -> PathBuf {
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
    #[cfg(windows)]
    return var("APPDATA").unwrap_or_default().join("Orion Dive");
    #[cfg(not(windows))]
    var("XDG_DATA_HOME").or_else(|| Some(std::env::home_dir()?.join(".local/share"))).unwrap_or_default().join("orion-dive")
}

/// For tests on one computer: no relays and no lookup of addresses.
fn local_only() -> bool { std::env::var_os("ORION_DIVE_LOCAL").is_some() }

/// Tries until it works. Right after a start of the computer there may be no network yet.
async fn network(key_file: PathBuf) -> Link {
    loop {
        if let Ok(link) = Link::start(Options { key_file: key_file.clone(), local_only: local_only() }).await { return link; }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
