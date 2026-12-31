//! Reads the controls of the front window through AT-SPI, the interface that screen readers use.

use std::{sync::atomic::{AtomicBool, Ordering}, time::Duration};

use anyhow::{Context, Result};
use futures_util::{StreamExt, stream};
use tokio::time::{Instant, timeout_at};
use zbus::{Connection, zvariant::OwnedObjectPath};

use crate::{Control, Controls, Rect, time_for};

const SERVICE: &str = "org.a11y.Bus";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const MOST_NODES: usize = 1500;

// Bits of the state set.
const ACTIVE: u64 = 1 << 1;
const CHECKED: u64 = 1 << 4;
const EDITABLE: u64 = 1 << 7;
const FOCUSED: u64 = 1 << 12;
const SELECTED: u64 = 1 << 23;
const SENSITIVE: u64 = 1 << 24;
const SHOWING: u64 = 1 << 25;

type Node = (String, OwnedObjectPath);

/// How the places that a program tells become places on the screen. Some count from the corner of their window, and not all in real pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit { pub scale: f64, pub x: f64, pub y: f64 }

impl Fit {
    fn place(&self, r: Rect) -> Rect {
        let (left, right) = [r.x, r.x.saturating_add(r.w)].map(|x| (x as f64 * self.scale + self.x).round() as i32).into();
        let (top, bottom) = [r.y, r.y.saturating_add(r.h)].map(|y| (y as f64 * self.scale + self.y).round() as i32).into();
        Rect { x: left, y: top, w: right.saturating_sub(left), h: bottom.saturating_sub(top) }
    }
}

pub struct Access { rt: Option<tokio::runtime::Runtime>, bus: Connection, session: Connection, awake: AtomicBool }

impl Access {
    pub fn new() -> Result<Self> {
        // The caller may be inside another runtime, so connecting happens on a thread of its own.
        std::thread::spawn(|| {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).thread_name("controls").enable_all().build()?;
            let (bus, session) = rt.block_on(async {
                let session = Connection::session().await?;
                let reply = session.call_method(Some(SERVICE), "/org/a11y/bus", Some(SERVICE), "GetAddress", &()).await?;
                let address: String = reply.body().deserialize()?;
                anyhow::Ok((zbus::connection::Builder::address(address.as_str())?.build().await?, session))
            }).context("the accessibility service does not answer")?;
            Ok(Self { rt: Some(rt), bus, session, awake: AtomicBool::new(false) })
        }).join().unwrap_or_else(|_| Err(anyhow::anyhow!("the accessibility connection failed")))
    }

    /// Blocks this thread for a moment. Call it from a blocking thread. `fit` gets the name of the window and the place that it claims for itself. Where that
    /// cannot be brought to the screen, nothing is told at all, because a control in the wrong place is worse than none.
    pub fn front_window(&self, fit: impl Fn(&str, Rect) -> Option<Fit>, screen: Rect) -> Controls {
        let Some(rt) = &self.rt else { return Controls::default() };
        rt.block_on(async {
            // Whoever has just been woken needs a moment until its controls are there.
            let woken = !self.awake.swap(true, Ordering::Relaxed) && timeout_at(Instant::now() + Duration::from_millis(500), wake(&self.session)).await.is_ok_and(|w| w.unwrap_or(false));
            for _ in 0..if woken { 8 } else { 0 } {
                if active_window(&self.bus).await.is_some() { break; }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            collect(&self.bus, fit, screen).await
        })
    }
}

/// Programs made with Qt, Firefox and everything built on Chromium tell nothing about their controls until somebody says that it is wanted. Screen readers say
/// it with this switch. It stays on afterwards, because nobody can know who else needs it by then. Tells whether it was off before.
async fn wake(session: &Connection) -> Result<bool> {
    let status = zbus::Proxy::new(session, SERVICE, "/org/a11y/bus", "org.a11y.Status").await?;
    if status.get_property("IsEnabled").await? { return Ok(false); }
    status.set_property("IsEnabled", true).await?;
    Ok(true)
}

impl Drop for Access {
    fn drop(&mut self) { if let Some(rt) = self.rt.take() { rt.shutdown_background(); } }
}

async fn ask<T>(bus: &Connection, node: &Node, interface: &str, method: &str) -> Result<T>
where T: serde::de::DeserializeOwned + zbus::zvariant::Type {
    let reply = bus.call_method(Some(node.0.as_str()), &node.1, Some(interface), method, &()).await?;
    Ok(reply.body().deserialize()?)
}

/// A property that holds a text, or nothing where there is none.
async fn property(bus: &Connection, node: &Node, interface: &str, what: &str) -> String {
    let Ok(reply) = bus.call_method(Some(node.0.as_str()), &node.1, Some("org.freedesktop.DBus.Properties"), "Get", &(interface, what)).await else { return String::new() };
    reply.body().deserialize::<zbus::zvariant::OwnedValue>().ok().and_then(|v| String::try_from(v).ok()).unwrap_or_default()
}

async fn name(bus: &Connection, node: &Node) -> String { property(bus, node, ACCESSIBLE, "Name").await }

async fn state(bus: &Connection, node: &Node) -> u64 {
    let bits: Vec<u32> = ask(bus, node, ACCESSIBLE, "GetState").await.unwrap_or_default();
    bits.first().copied().unwrap_or(0) as u64 | (bits.get(1).copied().unwrap_or(0) as u64) << 32
}

async fn extents(bus: &Connection, node: &Node) -> Rect {
    let reply = bus.call_method(Some(node.0.as_str()), &node.1, Some("org.a11y.atspi.Component"), "GetExtents", &(0u32,)).await;
    let r: Option<(i32, i32, i32, i32)> = reply.ok().and_then(|r| r.body().deserialize().ok());
    r.map_or(Rect::default(), |(x, y, w, h)| Rect { x, y, w, h })
}

/// GTK 4 cannot tell where anything is. For the screen it puts every control into the corner, and inside of the window it forgets the margins on the way.
async fn is_lost(bus: &Connection, node: &Node) -> bool {
    let root = OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").ok();
    let Some(root) = root.map(|path| (node.0.clone(), path)) else { return false };
    let ask = |what| property(bus, &root, "org.a11y.atspi.Application", what);
    let (toolkit, version) = futures_util::join!(ask("ToolkitName"), ask("Version"));
    toolkit.eq_ignore_ascii_case("gtk") && version.starts_with('4')
}

const TEXT: &str = "org.a11y.atspi.Text";
/// So much of a text goes into the list.
const LONGEST: i32 = 160;

async fn text(bus: &Connection, node: &Node, from: i32, to: i32) -> String {
    let reply = bus.call_method(Some(node.0.as_str()), &node.1, Some(TEXT), "GetText", &(from, to)).await;
    reply.ok().and_then(|r| r.body().deserialize::<String>().ok()).unwrap_or_default()
}

/// The end of what a terminal shows. That is where something waits for an answer.
async fn last_lines(bus: &Connection, node: &Node) -> String {
    let count = bus.call_method(Some(node.0.as_str()), &node.1, Some("org.freedesktop.DBus.Properties"), "Get", &(TEXT, "CharacterCount")).await.ok()
        .and_then(|r| r.body().deserialize::<zbus::zvariant::OwnedValue>().ok()).and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
    // Below the last line there can be many empty ones.
    tail(&text(bus, node, (count - 4000).max(0), count).await, LONGEST as usize)
}

/// The last lines that fit, without the empty ones.
fn tail(text: &str, most: usize) -> String {
    let (mut lines, mut long) = (Vec::new(), 0);
    for line in text.lines().rev().map(str::trim_end).filter(|l| !l.is_empty()) {
        long += line.chars().count() + 3;
        if long > most && !lines.is_empty() { break; }
        lines.push(line.chars().skip(line.chars().count().saturating_sub(most)).collect::<String>());
    }
    lines.reverse();
    lines.join("\n")
}

async fn children(bus: &Connection, node: &Node) -> Vec<Node> { ask(bus, node, ACCESSIBLE, "GetChildren").await.unwrap_or_default() }

async fn active_window(bus: &Connection) -> Option<Node> {
    let root: Node = ("org.a11y.atspi.Registry".into(), OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").ok()?);
    let programs = children(bus, &root).await;
    let windows: Vec<Vec<Node>> = stream::iter(programs.iter()).map(|p| async move {
        // A program that hangs must not hold up the others.
        tokio::time::timeout(Duration::from_millis(120), children(bus, p)).await.unwrap_or_default()
    }).buffer_unordered(16).collect().await;
    let mut found: Vec<Node> = stream::iter(windows.into_iter().flatten()).map(|w| async move {
        (state(bus, &w).await & ACTIVE != 0).then_some(w)
    }).buffer_unordered(16).filter_map(|w| async { w }).collect().await;
    found.pop()
}

fn is_usable(role: &str) -> bool {
    matches!(role, "push button" | "button" | "toggle button" | "check box" | "radio button" | "menu item" | "check menu item"
        | "radio menu item" | "menu" | "combo box" | "entry" | "text" | "password text" | "link" | "page tab" | "list item" | "table cell"
        | "tree item" | "icon" | "slider" | "spin button" | "switch" | "push button menu")
}

fn is_readable(role: &str) -> bool { matches!(role, "label" | "heading" | "paragraph" | "status bar" | "static" | "alert" | "notification") }

async fn collect(bus: &Connection, fit: impl Fn(&str, Rect) -> Option<Fit>, screen: Rect) -> Controls {
    // A program that does not answer must not hold up the task.
    let start = Instant::now();
    let front = async {
        let w = active_window(bus).await?;
        let (name, own, lost) = futures_util::join!(name(bus, &w), extents(bus, &w), is_lost(bus, &w));
        (!lost).then_some((w, name, own))
    };
    let (window, title, own) = match timeout_at(start + time_for(0), front).await { Ok(Some(w)) => w, Ok(None) => return Vec::new().into(), Err(_) => return Controls::default() };
    let Some(fit) = fit(&title, own) else { return Vec::new().into() };
    let (mut list, mut level, mut seen, mut all) = (Vec::new(), vec![window], 0, true);
    while all && !level.is_empty() {
        all = level.len() <= MOST_NODES - seen;
        level.truncate(MOST_NODES - seen);
        seen += level.len();
        let mut nodes = stream::iter(std::mem::take(&mut level)).map(|node| look(bus, node, fit, screen)).buffered(48);
        loop {
            match timeout_at(start + time_for(list.len()), nodes.next()).await {
                Ok(Some((control, next))) => { list.extend(control); level.extend(next); }
                Ok(None) => break,
                Err(_) => { all = false; break; }
            }
        }
    }
    list.sort_by_key(|c: &Control| (c.rect.y / 14, c.rect.x));
    list.dedup_by(|a, b| a.name == b.name && a.rect == b.rect);
    Controls { list, all }
}

async fn look(bus: &Connection, node: Node, fit: Fit, screen: Rect) -> (Option<Control>, Vec<Node>) {
    let states = state(bus, &node).await;
    if states & SHOWING == 0 { return (None, Vec::new()); }
    let (role, name, rect, next) = futures_util::join!(
        ask::<String>(bus, &node, ACCESSIBLE, "GetRoleName"), name(bus, &node), extents(bus, &node), children(bus, &node));
    let role = role.unwrap_or_default();
    let rect = fit.place(rect);
    let (cx, cy) = rect.center();
    let writable = states & EDITABLE != 0 || matches!(role.as_str(), "entry" | "password text" | "terminal");
    let usable = is_usable(&role) || writable;
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if rect.w < 2 || rect.h < 2 || !screen.contains(cx, cy) || !(usable || is_readable(&role) && !name.is_empty()) { return (None, next); }
    let password = role == "password text";
    let mut value = Vec::new();
    if writable && !password {
        let t = if role == "terminal" { last_lines(bus, &node).await } else { text(bus, &node, 0, LONGEST).await };
        if !t.is_empty() { value.push(format!("\"{}\"", t.replace('\n', " / "))); }
    }
    for (bit, word) in [(CHECKED, "on"), (SELECTED, "selected"), (FOCUSED, "focused")] {
        if states & bit != 0 { value.push(word.into()); }
    }
    if usable && states & SENSITIVE == 0 { value.push("disabled".into()); }
    if usable && !writable && name.is_empty() && value.is_empty() && !next.is_empty() { return (None, next); }
    (Some(Control { role, name, value: value.join(", "), rect, usable, password }), next)
}
