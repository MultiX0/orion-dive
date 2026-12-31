//! What the system knows about this session: whether it is locked, what keeps the computer awake, and how a message reaches the one who sits there.
//! All of it goes over D-Bus on a thread of its own, so everybody may ask, from wherever they are.

use std::{sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc}, time::Duration};

use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use zbus::{Connection, Proxy, zvariant::{OwnedFd, OwnedObjectPath, Value}};

use super::lock;

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const NOTES: &str = "org.freedesktop.Notifications";
const NAME: &str = "Orion Dive";
const WHY: &str = "a device is connected";
/// A service that hangs must not hold anybody up for longer than this.
const PATIENCE: Duration = Duration::from_secs(3);

enum Wish { Awake(bool), Note(String, String) }

pub struct Session { wishes: UnboundedSender<(Wish, mpsc::Sender<Result<()>>)>, locked: Arc<AtomicBool>, first: Mutex<Option<mpsc::Receiver<()>>> }

impl Session {
    pub fn new() -> Self {
        let (wishes, mut heard) = unbounded_channel::<(Wish, mpsc::Sender<Result<()>>)>();
        let (known, first) = mpsc::channel();
        let locked = Arc::new(AtomicBool::new(false));
        let hint = locked.clone();
        let life = move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
            rt.block_on(async {
                let mut awake = None;
                let watch = watch_lock(&hint, known);
                tokio::pin!(watch);
                let mut watching = true;
                loop {
                    tokio::select! {
                        wish = heard.recv() => {
                            let Some((wish, answer)) = wish else { return };
                            let done = async { match wish {
                                Wish::Awake(true) if awake.is_some() => Ok(()),
                                Wish::Awake(true) => { awake = Some(Awake::new().await?); Ok(()) }
                                Wish::Awake(false) => { awake = None; Ok(()) }
                                Wish::Note(title, text) => note(&title, &text).await,
                            } };
                            let _ = answer.send(tokio::time::timeout(PATIENCE, done).await.unwrap_or_else(|_| Err(anyhow::anyhow!("the service does not answer"))));
                        }
                        _ = &mut watch, if watching => watching = false,
                    }
                }
            });
        };
        if let Err(e) = std::thread::Builder::new().name("session".into()).spawn(life) { eprintln!("nothing can be learned about this session: {e}"); }
        Self { wishes, locked, first: Mutex::new(Some(first)) }
    }

    /// What logind knows. GNOME, KDE, Cinnamon and light-locker tell it. Small lockers like i3lock, xscreensaver and swaylock tell nobody.
    pub fn locked(&self) -> bool {
        // Right after the start the first answer is still on its way.
        if let Some(first) = lock(&self.first).take() { let _ = first.recv_timeout(Duration::from_millis(300)); }
        self.locked.load(Ordering::Relaxed)
    }

    /// Only stops what happens on its own. Whoever sits at the computer can still send it to sleep.
    pub fn stay_awake(&self, on: bool) -> Result<()> { self.wish(Wish::Awake(on)) }

    pub fn note(&self, title: &str, text: &str) -> Result<()> { self.wish(Wish::Note(title.into(), text.into())) }

    fn wish(&self, wish: Wish) -> Result<()> {
        let (tell, answer) = mpsc::channel();
        self.wishes.send((wish, tell)).ok().context("the thread for the session has ended")?;
        answer.recv_timeout(PATIENCE * 2).context("the service does not answer")?
    }
}

/// `known` goes away as soon as the first answer is there, or when there will never be one.
async fn watch_lock(hint: &AtomicBool, known: mpsc::Sender<()>) -> Result<()> {
    let bus = Connection::system().await?;
    let manager = Proxy::new(&bus, LOGIND, "/org/freedesktop/login1", MANAGER).await?;
    // The session this program belongs to, or the one with the screen when it was started by a service.
    let path: OwnedObjectPath = match manager.call("GetSession", &("auto",)).await { Ok(p) => p, Err(_) => manager.call("GetSessionByPID", &(0u32,)).await? };
    let session = Proxy::new(&bus, LOGIND, path, "org.freedesktop.login1.Session").await?;
    let mut news = session.receive_property_changed::<bool>("LockedHint").await;
    hint.store(session.get_property("LockedHint").await?, Ordering::Relaxed);
    drop(known);
    while let Some(change) = news.next().await { if let Ok(on) = change.get().await { hint.store(on, Ordering::Relaxed); } }
    Ok(())
}

/// Keeps the computer awake for as long as it lives. The services notice by themselves when it is gone.
struct Awake { _lock: Option<OwnedFd>, _desktop: Option<Connection> }

impl Awake {
    async fn new() -> Result<Self> {
        let (lock, desktop) = futures_util::join!(Self::system(), Self::desktop());
        if let (Err(system), Err(desktop)) = (&lock, &desktop) { bail!("nothing here can keep the computer awake: {system:#}, {desktop:#}"); }
        Ok(Self { _lock: lock.ok(), _desktop: desktop.ok() })
    }

    async fn system() -> Result<OwnedFd> {
        let bus = Connection::system().await?;
        // Not "sleep", because since systemd 257 that also stops the one who chooses it in a menu.
        let reply = bus.call_method(Some(LOGIND), "/org/freedesktop/login1", Some(MANAGER), "Inhibit", &("idle", NAME, WHY, "block")).await?;
        Ok(reply.body().deserialize()?)
    }

    /// GNOME, KDE, Xfce and MATE send the computer to sleep by clocks of their own.
    async fn desktop() -> Result<Connection> {
        let bus = Connection::session().await?;
        let here = zbus::fdo::DBusProxy::new(&bus).await?;
        let mut done = false;
        for service in ["org.gnome.SessionManager", "org.freedesktop.PowerManagement"] {
            if !here.name_has_owner(service.try_into()?).await? { continue; }
            // Four stands for sleep.
            let asked = if service.contains("gnome") { bus.call_method(Some(service), "/org/gnome/SessionManager", Some(service), "Inhibit", &(NAME, 0u32, WHY, 4u32)).await }
                else { bus.call_method(Some(service), "/org/freedesktop/PowerManagement/Inhibit", Some("org.freedesktop.PowerManagement.Inhibit"), "Inhibit", &(NAME, WHY)).await };
            done |= asked.is_ok();
        }
        if !done { bail!("the desktop has no service for it"); }
        Ok(bus)
    }
}

async fn note(title: &str, text: &str) -> Result<()> {
    let bus = Connection::session().await?;
    let notes = Proxy::new(&bus, NOTES, "/org/freedesktop/Notifications", NOTES).await?;
    let can: Vec<String> = notes.call("GetCapabilities", &()).await?;
    // The name of a device is written by whoever owns it. It must not become a link here.
    let text = if can.iter().any(|c| c == "body-markup") { text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") } else { text.into() };
    let hints = std::collections::HashMap::from([("desktop-entry", Value::from("io.github.multix0.orion_dive"))]);
    let _: u32 = notes.call("Notify", &(NAME, 0u32, "io.github.multix0.orion_dive", title, text, Vec::<&str>::new(), hints, -1i32)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, io::Read, process::{Child, Command, Stdio}, time::Instant};

    use zbus::{fdo, zvariant::OwnedValue};

    use super::*;
    use crate::{Closed, Machine, MouseButton, linux::x11::{X11, screen::tests::Xvfb}};

    type Calls = Arc<Mutex<Vec<String>>>;

    /// What logind offers, as far as it is needed here. Nothing real is locked or kept awake.
    struct Manager { calls: Calls, held: Arc<Mutex<Option<std::io::PipeReader>>> }

    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl Manager {
        fn get_session(&self, id: &str) -> fdo::Result<OwnedObjectPath> {
            if id != "auto" { return Err(fdo::Error::InvalidArgs(id.into())); }
            Ok(OwnedObjectPath::try_from("/org/freedesktop/login1/session/_31").unwrap())
        }

        fn inhibit(&self, what: &str, who: &str, _why: &str, mode: &str) -> OwnedFd {
            lock(&self.calls).push(format!("{what} {who} {mode}"));
            let (reader, writer) = std::io::pipe().unwrap();
            *lock(&self.held) = Some(reader);
            std::os::fd::OwnedFd::from(writer).into()
        }
    }

    struct Here { locked: bool }

    #[zbus::interface(name = "org.freedesktop.login1.Session")]
    impl Here {
        #[zbus(property)]
        fn locked_hint(&self) -> bool { self.locked }
    }

    struct Notes(Calls);

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Notes {
        fn get_capabilities(&self) -> Vec<String> { vec!["body".into(), "body-markup".into()] }
        #[allow(clippy::too_many_arguments)]
        fn notify(&self, name: &str, _old: u32, _icon: &str, title: &str, text: &str, _actions: Vec<String>, _hints: HashMap<String, OwnedValue>, _time: i32) -> u32 {
            lock(&self.0).push(format!("{name}: {title}: {text}"));
            1
        }
    }

    struct Power(Calls);

    #[zbus::interface(name = "org.freedesktop.PowerManagement.Inhibit")]
    impl Power { fn inhibit(&self, who: &str, _why: &str) -> u32 { lock(&self.0).push(format!("sleep {who}")); 7 } }

    struct Bus(Child);

    impl Bus {
        fn new(address: &str) -> Self { Self(Command::new("dbus-daemon").args(["--session", "--nofork", "--nopidfile", &format!("--address={address}")]).stdin(Stdio::null()).spawn().unwrap()) }
    }

    impl Drop for Bus { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }

    fn soon(mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while !done() { if start.elapsed() > Duration::from_secs(3) { return false; } std::thread::sleep(Duration::from_millis(5)); }
        true
    }

    #[test]
    fn the_session_tells_that_it_is_locked_and_the_computer_stays_awake() {
        let _turn = lock(&crate::linux::TURN);
        if Command::new("dbus-daemon").arg("--version").output().is_err() { return println!("skipped, there is no dbus-daemon"); }
        let folder = std::env::temp_dir().join(format!("orion-dive-session-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let address = |name: &str| format!("unix:path={}/{name}", folder.display());
        let buses = [Bus::new(&address("system")), Bus::new(&address("session"))];
        // SAFETY: the tests that need the environment take turns.
        unsafe { std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", address("system")); std::env::set_var("DBUS_SESSION_BUS_ADDRESS", address("session")); }
        // Without any service nothing breaks, and nobody claims that something was done.
        let alone = Session::new();
        assert!(!alone.locked());
        assert!(alone.stay_awake(true).is_err() && alone.stay_awake(false).is_ok() && alone.note("Title", "Text").is_err());

        let (calls, held) = (Calls::default(), Arc::new(Mutex::new(None)));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (system, _session) = rt.block_on(async {
            let build = |name| zbus::connection::Builder::address(address(name).as_str()).unwrap();
            (
                build("system").serve_at("/org/freedesktop/login1", Manager { calls: calls.clone(), held: held.clone() }).unwrap()
                    .serve_at("/org/freedesktop/login1/session/_31", Here { locked: true }).unwrap().name(LOGIND).unwrap().build().await.unwrap(),
                build("session").serve_at("/org/freedesktop/Notifications", Notes(calls.clone())).unwrap().name(NOTES).unwrap()
                    .serve_at("/org/freedesktop/PowerManagement/Inhibit", Power(calls.clone())).unwrap().name("org.freedesktop.PowerManagement").unwrap().build().await.unwrap(),
            )
        });
        let s = Session::new();
        assert!(s.locked(), "it was locked before the program came");
        let set = |on: bool| rt.block_on(async {
            let here = system.object_server().interface::<_, Here>("/org/freedesktop/login1/session/_31").await.unwrap();
            here.get_mut().await.locked = on;
            here.get().await.locked_hint_changed(here.signal_emitter()).await.unwrap();
        });
        for on in [false, true, false] { set(on); assert!(soon(|| s.locked() == on)); }

        s.stay_awake(true).unwrap();
        s.stay_awake(true).unwrap();
        assert_eq!(*lock(&calls), ["idle Orion Dive block", "sleep Orion Dive"]);
        let mut pipe = lock(&held).take().unwrap();
        s.stay_awake(false).unwrap();
        // The end of the pipe is what lets logind go on.
        assert_eq!(pipe.read(&mut [0; 1]).unwrap(), 0);

        lock(&calls).clear();
        s.note("Orion Dive", "<a href=\"x\">Tom & Jerry</a> is connected").unwrap();
        assert_eq!(*lock(&calls), ["Orion Dive: Orion Dive: &lt;a href=\"x\"&gt;Tom &amp; Jerry&lt;/a&gt; is connected"]);
        s.stay_awake(true).unwrap();
        let mut pipe = lock(&held).take().unwrap();
        drop(s);
        assert_eq!(pipe.read(&mut [0; 1]).unwrap(), 0, "the end of the program lets the computer sleep again");

        // The same as a guest on an X server meets it.
        if let Some(server) = Xvfb::start("320x200x24") {
            unsafe { std::env::set_var("DISPLAY", &server.1) };
            set(true);
            let m = X11::new().unwrap();
            let closed = |r: Result<()>| r.is_err_and(|e| e.downcast_ref() == Some(&Closed::Locked));
            assert!(closed(m.capture().map(|_| ())) && closed(m.type_text("secret\n")) && closed(m.move_to(5, 5)) && closed(m.button(MouseButton::Left, true)) && closed(m.controls().map(|_| ())));
            set(false);
            assert!(soon(|| m.capture().is_ok()));
            m.move_to(12, 34).unwrap();
            assert_eq!(m.pointer().unwrap(), (12, 34));
            lock(&calls).clear();
            m.stay_awake(true).unwrap();
            assert_eq!(lock(&calls).len(), 2);
            unsafe { std::env::remove_var("DISPLAY") };
        }
        unsafe { std::env::remove_var("DBUS_SYSTEM_BUS_ADDRESS"); std::env::remove_var("DBUS_SESSION_BUS_ADDRESS"); }
        drop(buses);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
