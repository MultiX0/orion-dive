//! Where the front window stands. Programs tell the places of their controls only from their own corner, and the corner is a secret of the desktop.
//! It is told here only where it is certain: from sway itself, for windows that fill the screen or all of it that the panels leave, for programs of the X
//! server, and where the window can be recognized in the picture of the screen, by its own picture or by the line that labwc draws around it.

use std::{io::{Read, Write}, os::unix::net::UnixStream, sync::Mutex, time::Duration};

use serde_json::Value;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop, protocol::wl_surface::WlSurface};
use wayland_protocols::xdg::shell::client::{
    xdg_popup::{self, XdgPopup}, xdg_positioner::{self, XdgPositioner}, xdg_surface::{self, XdgSurface}, xdg_wm_base::{self, XdgWmBase},
};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1::Layer, zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1}};
use x11rb::protocol::xproto::ConnectionExt as _;

use super::{super::{access::Fit, lock}, outline::{self, Outline}, portrait::{self, Portrait}, screen, wire::{State, Wire}};
use crate::Rect;

/// Titles are not higher than this, in the units of the layout.
const TITLE: i32 = 64;

/// What was found last: the window, its size, and what it was recognized by.
#[derive(Default)]
pub struct Memory(Mutex<Option<(u64, (i32, i32), Sign)>>);

enum Sign { Portrait(Portrait), Line(Outline) }

/// `own` is the place that the window claims for itself. Its size is right, and its corner is what it counts from. `name` is what it calls itself.
pub fn fit(wire: &Wire, memory: &Memory, name: &str, own: Rect) -> Option<Fit> {
    let (id, title, app, maximized, fullscreen, scale, at, (w, h), alone) = {
        let state = wire.state();
        let (screen, top) = (state.screen()?, state.tops.front());
        let top = top.map(|t| (t.id, t.title.clone(), t.app.clone(), t.maximized, t.fullscreen)).unwrap_or_default();
        (top.0, top.1, top.2, top.3, top.4, screen.scale(), screen.at, screen.logical(), state.screens() == 1)
    };
    // A program can believe that it is in front while another one is.
    if !(name.is_empty() || title.is_empty() || title.contains(name) || name.contains(&title)) { return None; }
    // From a corner in the units of the layout, with the first screen at its corner.
    let from = |x: i32, y: i32| Some(Fit { scale, x: (x - at.0 - own.x) as f64 * scale, y: (y - at.1 - own.y) as f64 * scale });
    if std::env::var_os("SWAYSOCK").is_some() { let r = sway()?; return if near((r.w, r.h), own) { from(r.x, r.y) } else { None }; }
    if fullscreen && alone && (own.w, own.h) == (w, h) { return from(at.0, at.1); }
    if maximized && alone && let Some(u) = usable(wire) && own.w == u.w && (0..=TITLE).contains(&(u.h - own.h)) {
        // Only a title is drawn around such a window, and it lies above the content.
        return from(u.x, u.y + u.h - own.h);
    }
    if let Some(r) = x11(&title) && near((r.w, r.h), own) { return from(r.x, r.y); }
    if maximized || fullscreen { return None; }
    let size = [own.w, own.h].map(|n| (n as f64 * scale).round() as i32).into();
    let corner = |(x, y): (i32, i32)| Some(Fit { scale, x: x as f64 - own.x as f64 * scale, y: y as f64 - own.y as f64 * scale });
    let picture = screen::capture(wire).ok()?;
    let mut memory = lock(&memory.0);
    if let Some((_, _, sign)) = memory.as_ref().filter(|m| (m.0, m.1) == (id, size)) {
        let still = match sign { Sign::Portrait(p) => p.still(&picture), Sign::Line(o) => outline::still(&picture, size, o).then_some((o.x, o.y)) };
        if let Some(place) = still { return corner(place); }
    }
    *memory = None;
    // The picture of a window is drawn in the units of the layout, so it can be compared only when these are real pixels.
    if scale == 1.0 && let Some((p, place)) = portrait::find(wire, &title, &app, size, &picture) {
        *memory = Some((id, size, Sign::Portrait(p)));
        return corner(place);
    }
    let found = outline::find(&picture, size, (TITLE as f64 * scale) as i32);
    let [one] = found.as_slice() else { return None };
    *memory = Some((id, size, Sign::Line(*one)));
    corner((one.x, one.y))
}

fn near(size: (i32, i32), own: Rect) -> bool { size.0.abs_diff(own.w) <= 1 && size.1.abs_diff(own.h) <= 1 }

/// The content of the front window, as sway tells it.
fn sway() -> Option<Rect> {
    let tree: Value = serde_json::from_slice(&ask_sway(4, "")?).ok()?;
    let mut nodes = vec![&tree];
    while let Some(n) = nodes.pop() {
        if n["focused"] == true && !n["pid"].is_null() {
            let [r, inner] = [&n["rect"], &n["window_rect"]].map(|r| ["x", "y", "width", "height"].map(|k| r[k].as_i64().unwrap_or(0) as i32));
            return Some(Rect { x: r[0] + inner[0], y: r[1] + inner[1], w: inner[2], h: inner[3] });
        }
        nodes.extend(["nodes", "floating_nodes"].iter().filter_map(|k| n[*k].as_array()).flatten());
    }
    None
}

/// One question to sway and its answer: a word to know each other by, the length, the kind, and then JSON.
fn ask_sway(kind: u32, text: &str) -> Option<Vec<u8>> {
    let mut line = UnixStream::connect(std::env::var_os("SWAYSOCK")?).ok()?;
    line.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
    line.write_all(&[b"i3-ipc", &(text.len() as u32).to_ne_bytes()[..], &kind.to_ne_bytes(), text.as_bytes()].concat()).ok()?;
    let mut head = [0; 14];
    line.read_exact(&mut head).ok()?;
    let mut body = vec![0; u32::from_ne_bytes(head[6..10].try_into().ok()?).min(64 << 20) as usize];
    line.read_exact(&mut body).ok()?;
    Some(body)
}

/// The front window of the X server that serves older programs. The server is not started for this question.
fn x11(title: &str) -> Option<Rect> {
    let number = std::env::var("DISPLAY").ok()?;
    let runs = std::fs::read_dir("/proc").ok()?.flatten().any(|p| {
        std::fs::read(p.path().join("comm")).is_ok_and(|c| c.starts_with(b"Xwayland")) && std::fs::read(p.path().join("cmdline")).is_ok_and(|c| c.split(|b| *b == 0).any(|w| w == number.as_bytes()))
    });
    if !runs { return None; }
    let (x, screen) = x11rb::connect(Some(&number)).ok()?;
    let root = x11rb::connection::Connection::setup(&x).roots[screen].root;
    let atom = |name: &str| Some(x.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
    let (active, name) = (atom("_NET_ACTIVE_WINDOW")?, atom("_NET_WM_NAME")?);
    let w = x.get_property(false, root, active, x11rb::NONE, 0, 1).ok()?.reply().ok()?.value32()?.next().filter(|w| *w != 0)?;
    // The desktop forgets sometimes that a window of the other kind is in front now.
    let called = x.get_property(false, w, name, x11rb::NONE, 0, 1024).ok()?.reply().ok()?.value;
    if !called.is_empty() && !title.is_empty() && String::from_utf8_lossy(&called) != title { return None; }
    let (size, corner) = (x.get_geometry(w).ok()?.reply().ok()?, x.translate_coordinates(w, root, 0, 0).ok()?.reply().ok()?);
    Some(Rect { x: corner.dst_x.into(), y: corner.dst_y.into(), w: size.width.into(), h: size.height.into() })
}

/// Something that is never shown. The desktop still has to say how large it would be, and where a menu of it would open.
pub struct Probe { surface: WlSurface, layer: ZwlrLayerSurfaceV1, menu: Option<(WlSurface, XdgSurface, XdgPopup)>, size: Option<(i32, i32)>, corner: Option<(i32, i32)> }

impl Drop for Probe {
    fn drop(&mut self) {
        if let Some((surface, xdg, popup)) = self.menu.take() { popup.destroy(); xdg.destroy(); surface.destroy(); }
        self.layer.destroy();
        self.surface.destroy();
    }
}

impl Probe {
    fn new(state: &State, qh: &QueueHandle<State>, zone: i32, margin: i32) -> Option<Self> {
        let surface = state.tools.compositor.create_surface(qh, ());
        let layer = state.tools.layers.as_ref()?.get_layer_surface(&surface, Some(&state.screen()?.wl), Layer::Bottom, "orion-dive".into(), qh, ());
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(zone);
        layer.set_margin(margin, margin, margin, margin);
        surface.commit();
        Some(Self { surface, layer, menu: None, size: None, corner: None })
    }

    /// A menu that shall open far beyond the upper left corner is pushed back to the edge of the screen. How far it then lies from its parent tells where the parent is.
    fn open(&mut self, base: &XdgWmBase, state: &super::wire::Tools, qh: &QueueHandle<State>) {
        let surface = state.compositor.create_surface(qh, ());
        let xdg = base.get_xdg_surface(&surface, qh, ());
        let p = base.create_positioner(qh, ());
        p.set_size(1, 1);
        p.set_anchor_rect(0, 0, 1, 1);
        p.set_anchor(xdg_positioner::Anchor::TopLeft);
        p.set_gravity(xdg_positioner::Gravity::BottomRight);
        p.set_offset(-20_000, -20_000);
        p.set_constraint_adjustment(xdg_positioner::ConstraintAdjustment::SlideX | xdg_positioner::ConstraintAdjustment::SlideY);
        let popup = xdg.get_popup(None, &p, qh, ());
        p.destroy();
        self.layer.get_popup(&popup);
        surface.commit();
        self.menu = Some((surface, xdg, popup));
    }
}

/// What the panels leave of the screen, in the units of the layout.
fn usable(wire: &Wire) -> Option<Rect> {
    const MARGIN: i32 = 7;
    let at = {
        let mut state = wire.state();
        // The first one lies where it is known to lie, and shows whether the desktop pushes menus back as expected.
        let probes = [Probe::new(&state, &wire.qh, -1, MARGIN)?, Probe::new(&state, &wire.qh, 0, 0)?];
        state.probes = probes.into();
        state.screen()?.at
    };
    wire.flush().ok()?;
    let answer = wire.wait(Duration::from_millis(300), |s| {
        let all: Option<Vec<_>> = s.probes.iter().map(|p| Some((p.size?, p.corner?))).collect();
        all.filter(|a| a.len() == 2)
    });
    wire.state().probes.clear();
    let _ = wire.flush();
    let [(_, known), ((w, h), corner)] = answer?[..] else { return None };
    (known == (-MARGIN, -MARGIN)).then_some(Rect { x: at.0 - corner.0, y: at.1 - corner.1, w, h })
}

impl State {
    /// The answers to a probe come to the same place as those to the frame.
    pub fn probed(&mut self, layer: &ZwlrLayerSurfaceV1, event: &zwlr_layer_surface_v1::Event, qh: &QueueHandle<Self>) -> bool {
        let (tools, base) = (self.tools.clone(), self.tools.base.clone());
        let Some(probe) = self.probes.iter_mut().find(|p| p.layer.id() == layer.id()) else { return false };
        if let (zwlr_layer_surface_v1::Event::Configure { width, height, .. }, Some(base)) = (event, base) && probe.size.replace((*width as i32, *height as i32)).is_none() { probe.open(&base, &tools, qh); }
        true
    }
}

impl Dispatch<XdgPopup, ()> for State {
    fn event(state: &mut Self, popup: &XdgPopup, event: xdg_popup::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let xdg_popup::Event::Configure { x, y, .. } = event else { return };
        if let Some(p) = state.probes.iter_mut().find(|p| p.menu.as_ref().is_some_and(|m| m.2.id() == popup.id())) { p.corner = Some((x, y)); }
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn event(_: &mut Self, base: &XdgWmBase, event: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = event { base.pong(serial); }
    }
}

impl Dispatch<XdgSurface, ()> for State {
    fn event(_: &mut Self, xdg: &XdgSurface, event: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = event { xdg.ack_configure(serial); }
    }
}

delegate_noop!(State: ignore XdgPositioner);
