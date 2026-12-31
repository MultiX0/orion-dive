//! Turns actions into pointer, keyboard and shell work.

use std::{sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};

use anyhow::{Context as _, Result, bail};
use dive_host::{Machine, MouseButton, keys::Key};
use tokio::{io::{AsyncRead, AsyncReadExt}, sync::watch, task::JoinHandle};

use crate::{Flow, action::Action, secrets};

/// Tells work on another thread whether it may go on.
#[derive(Clone)]
pub struct Rein { flow: watch::Receiver<Flow>, left: Arc<AtomicBool> }

/// Whoever waits for such work holds this. When it goes, the work ends, also when the next request is running already.
pub struct Waiting(Arc<AtomicBool>);

impl Drop for Waiting { fn drop(&mut self) { self.0.store(true, Ordering::Release); } }

impl Rein {
    pub fn new(flow: &watch::Receiver<Flow>) -> (Self, Waiting) {
        let left = Arc::new(AtomicBool::new(false));
        (Self { flow: flow.clone(), left: left.clone() }, Waiting(left))
    }

    pub fn over(&self) -> bool { self.left.load(Ordering::Acquire) || *self.flow.borrow() == Flow::Stop }

    /// Between two movements. When somebody else has taken the mouse, nobody knows where the next one would land.
    pub fn check(&self) -> Result<()> {
        if self.over() { bail!("stopped"); }
        if *self.flow.borrow() == Flow::Pause { bail!("the user has taken over in the middle of this step, look at the screen before you go on"); }
        Ok(())
    }
}

/// Keys and buttons that are down go up again, whatever happens in between.
struct Down<'a> { m: &'a dyn Machine, keys: Vec<Key>, button: Option<MouseButton> }

impl<'a> Down<'a> {
    fn none(m: &'a dyn Machine) -> Self { Self { m, keys: Vec::new(), button: None } }
    fn keys(m: &'a dyn Machine, keys: &[Key]) -> Result<Self> {
        let mut d = Self::none(m);
        for k in keys { d.keys.push(*k); m.key(*k, true)?; }
        Ok(d)
    }
    fn button(m: &'a dyn Machine, b: MouseButton) -> Result<Self> { let mut d = Self::none(m); d.button = Some(b); m.button(b, true)?; Ok(d) }
}

impl Drop for Down<'_> {
    fn drop(&mut self) {
        if let Some(b) = self.button { let _ = self.m.button(b, false); }
        for k in self.keys.iter().rev() { let _ = self.m.key(*k, false); }
    }
}

/// Types in pieces, so that a long text can be stopped in the middle, also by a window that comes to the front on its own. It would get the rest.
pub fn type_out(m: &dyn Machine, text: &str, rein: &Rein) -> Result<()> {
    let front = || m.windows().ok()?.into_iter().find(|w| w.front).map(|w| w.id);
    let characters: Vec<char> = text.chars().collect();
    let first = if characters.len() > 40 { front() } else { None };
    for (i, piece) in characters.chunks(40).enumerate() {
        rein.check()?;
        if i > 0 && first.zip(front()).is_some_and(|(a, b)| a != b) { bail!("another window has come to the front in the middle of the text, look at the screen before you go on"); }
        m.type_text(&piece.iter().collect::<String>())?;
    }
    Ok(())
}

/// Moves the pointer in a short eased path, so that programs see it arrive and people can follow it.
pub fn glide(m: &dyn Machine, x: i32, y: i32) -> Result<()> {
    let (x0, y0) = m.pointer()?;
    const STEPS: i32 = 9;
    for i in 1..=STEPS {
        let t = i as f64 / STEPS as f64;
        let k = 1.0 - (1.0 - t).powi(3);
        m.move_to(x0 + ((x - x0) as f64 * k).round() as i32, y0 + ((y - y0) as f64 * k).round() as i32)?;
        if i < STEPS { std::thread::sleep(Duration::from_millis(5)); }
    }
    Ok(())
}

pub fn click(m: &dyn Machine, button: MouseButton, times: u8) -> Result<()> {
    for i in 0..times {
        if i > 0 { std::thread::sleep(Duration::from_millis(35)); }
        m.button(button, true)?;
        std::thread::sleep(Duration::from_millis(18));
        m.button(button, false)?;
    }
    Ok(())
}

pub fn act(m: &dyn Machine, action: &Action, place: Option<(i32, i32)>, end: Option<(i32, i32)>, rein: &Rein) -> Result<()> {
    rein.check()?;
    if let Some((x, y)) = place { glide(m, x, y)?; rein.check()?; }
    match action {
        Action::Click { button, times, hold, .. } => { let _held = Down::keys(m, hold)?; click(m, *button, *times) }
        Action::Drag { .. } => {
            let (x, y) = end.context("the drag has no end")?;
            let _held = Down::button(m, MouseButton::Left)?;
            std::thread::sleep(Duration::from_millis(50));
            glide(m, x, y)?;
            std::thread::sleep(Duration::from_millis(50));
            Ok(())
        }
        Action::Hold { down } => m.button(MouseButton::Left, *down),
        Action::Scroll { dx, dy, .. } => m.scroll(*dx, *dy),
        Action::Type { text } => type_out(m, text, rein),
        Action::Key { keys, repeat } => { for _ in 0..*repeat { rein.check()?; m.chord(keys)?; } Ok(()) }
        Action::HoldKey { keys, seconds } => {
            let _held = Down::keys(m, keys)?;
            let start = Instant::now();
            while start.elapsed().as_secs_f64() < *seconds { rein.check()?; std::thread::sleep(Duration::from_millis(15)); }
            Ok(())
        }
        _ => Ok(()),
    }
}

pub async fn run(command: &str) -> Result<String> {
    const LIMIT: Duration = Duration::from_secs(60);
    #[cfg(windows)]
    let (shell, flags) = ("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command"][..]);
    #[cfg(not(windows))]
    let (shell, flags) = ("sh", &["-c"][..]);
    let mut child = tokio::process::Command::new(shell);
    child.args(flags).arg(command).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(unix)]
    child.process_group(0);
    #[cfg(windows)]
    child.creation_flags(NO_WINDOW);
    if let Some(home) = std::env::home_dir() { child.current_dir(home); }
    // Nothing secret from our own environment reaches a command.
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_uppercase();
        if ["KEY", "TOKEN", "SECRET", "PASSW", "CREDENTIAL"].iter().any(|w| upper.contains(w)) { child.env_remove(&name); }
    }
    let mut child = child.spawn()?;
    let mut family = Family(child.id());
    let printed = (gather(child.stdout.take().context("no output")?), gather(child.stderr.take().context("no output")?));
    let status = tokio::time::timeout(LIMIT, child.wait()).await.context("the command did not end within a minute")??;
    // What it left running on purpose may stay, also when that still has the output open.
    family.0 = None;
    let ((mut text, more), (errors, others)) = tokio::join!(printed.0.beginning(), printed.1.beginning());
    text.push_str(&errors);
    let text = secrets::hide(text.trim());
    let count = text.chars().count() + more + others;
    let mut shown: String = text.chars().take(6000).collect();
    if count > 6000 { shown.push_str(&format!("\n({} more characters)", count - 6000)); }
    let code = status.code().unwrap_or(-1);
    Ok(format!("exit {code}\n<output>\n{}\n</output>", inside(&shown)))
}

/// What a command prints, as far as somebody will read it. The rest is taken in and dropped, so that nothing has to wait for a reader.
struct Printed { kept: Arc<Mutex<(Vec<u8>, usize)>>, end: JoinHandle<()> }

fn gather(mut from: impl AsyncRead + Unpin + Send + 'static) -> Printed {
    const MOST: usize = 200_000;
    let kept = Arc::<Mutex<(Vec<u8>, usize)>>::default();
    let into = kept.clone();
    let end = tokio::spawn(async move {
        let mut part = vec![0; 16_384];
        while let Ok(n @ 1..) = from.read(&mut part).await {
            let mut kept = into.lock().unwrap_or_else(|e| e.into_inner());
            let room = n.min(MOST - kept.0.len());
            kept.0.extend_from_slice(&part[..room]);
            kept.1 += n - room;
        }
    });
    Printed { kept, end }
}

impl Printed {
    /// The text, and how much more there was.
    async fn beginning(self) -> (String, usize) {
        let _ = tokio::time::timeout(Duration::from_secs(1), self.end).await;
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        (String::from_utf8_lossy(&kept.0).into_owned(), kept.1)
    }
}

/// A printed closing tag must not look like the end of the output.
fn inside(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("</") {
        let after = &rest[i + 2..];
        out.push_str(&rest[..i]);
        out.push_str(if after.trim_start().get(..6).is_some_and(|w| w.eq_ignore_ascii_case("output")) { "< /" } else { "</" });
        rest = after;
    }
    out + rest
}

/// Ends a command with everything it has started, when nobody waits for it any more.
struct Family(Option<u32>);

impl Drop for Family {
    fn drop(&mut self) {
        let Some(id) = self.0 else { return };
        #[cfg(unix)]
        let mut end = { let mut c = std::process::Command::new("sh"); c.args(["-c", &format!("kill -s KILL -- -{id}")]); c };
        #[cfg(windows)]
        let mut end = { let mut c = std::process::Command::new("taskkill"); c.args(["/F", "/T", "/PID", &id.to_string()]); std::os::windows::process::CommandExt::creation_flags(&mut c, NO_WINDOW); c };
        let _ = end.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    }
}

/// Keeps a black window from flashing up.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

#[cfg(all(test, unix))]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn work_ends_when_nobody_waits_for_it_any_more() {
        let (set, flow) = watch::channel(Flow::Run);
        let (rein, waiting) = Rein::new(&flow);
        assert!(rein.check().is_ok());
        set.send_replace(Flow::Pause);
        assert!(!rein.over() && rein.check().unwrap_err().to_string().contains("taken over"));
        set.send_replace(Flow::Stop);
        assert!(rein.over());
        // The next request has begun, but this work was for the last one.
        drop(waiting);
        set.send_replace(Flow::Run);
        assert!(rein.over() && rein.check().is_err());
    }

    #[test]
    fn a_printed_end_is_no_end() {
        for t in ["a</output>b", "</OUTPUT >", "</ output>", "</out</output>put>", "</\noutput>"] { let s = inside(t).to_lowercase(); assert!(!s.contains("</output") && !s.contains("</ output") && !s.contains("</\noutput"), "{t}: {s}"); }
        for t in ["", "</", "<p>x</p></div>", "a < b", "</outpüt>", "</ö"] { assert_eq!(inside(t), t); }
    }

    #[tokio::test]
    async fn a_command_that_nobody_waits_for_ends_with_its_children() {
        let mark = format!("97{}", std::process::id());
        let start = Instant::now();
        let asked = tokio::time::timeout(Duration::from_millis(400), run(&format!("(sleep {mark}; echo late) & sleep {mark}"))).await;
        assert!(asked.is_err() && start.elapsed() < Duration::from_secs(3));
        tokio::time::sleep(Duration::from_millis(200)).await;
        let left = std::fs::read_dir("/proc").unwrap().flatten().filter_map(|p| std::fs::read(p.path().join("cmdline")).ok()).filter(|c| String::from_utf8_lossy(c) == format!("sleep\0{mark}\0")).count();
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn only_the_beginning_of_a_long_output_is_kept() {
        let (text, more) = gather(tokio::io::repeat(b'a').take(3_000_000)).beginning().await;
        assert!(text.len() < 1_000_000 && text.len() + more == 3_000_000);
        assert!(run("yes | head -c 100000").await.unwrap().contains("(93999 more characters)"));
    }

    #[tokio::test]
    async fn what_keeps_running_does_not_hold_the_step_up() {
        let (mark, start) = (format!("7.{}", std::process::id()), Instant::now());
        assert!(run(&format!("sleep {mark} & echo started")).await.unwrap().contains("started") && start.elapsed() < Duration::from_secs(5));
        assert!(std::fs::read_dir("/proc").unwrap().flatten().filter_map(|p| std::fs::read(p.path().join("cmdline")).ok()).any(|c| String::from_utf8_lossy(&c) == format!("sleep\0{mark}\0")));
    }

    #[tokio::test]
    async fn a_command_may_leave_something_running() {
        let mark = format!("3.{}", std::process::id());
        assert!(run(&format!("sleep {mark} > /dev/null 2>&1 & echo started")).await.unwrap().contains("started"));
        assert!(std::fs::read_dir("/proc").unwrap().flatten().filter_map(|p| std::fs::read(p.path().join("cmdline")).ok()).any(|c| String::from_utf8_lossy(&c) == format!("sleep\0{mark}\0")));
    }
}
