//! What this program puts on the screen itself: a thin frame while the model works, one invisible point, and the wish that the screen stays lit.
//!
//! The point tells whether the screen is locked. No protocol says that to other programs, but a lock covers everything there is, and a compositor draws
//! only what can be seen. It tells the point whenever it has been drawn.

use std::{fs::File, io::Write, os::fd::AsFd, time::{Duration, Instant}};

use anyhow::Result;
use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, backend::ObjectId,
    protocol::{wl_buffer::WlBuffer, wl_callback::{self, WlCallback}, wl_shm::{Format, WlShm}, wl_surface::WlSurface},
};
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer,
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

use super::{screen::Errand, wire::{PATIENCE, State, Wire}};

const COLOUR: u32 = 0xffa8_ccd8;
const THICK: u32 = 3;
/// Nobody locks a screen and is in danger already after so short a time.
const FRESH: Duration = Duration::from_millis(150);
/// Whoever looks asks again and again. After so long without a question nobody does any more.
const LINGER: Duration = Duration::from_secs(5);
/// A point that can be seen is drawn with the next picture. When it takes longer than a few of them, something is odd.
const DOUBT: Duration = Duration::from_millis(60);

#[derive(Default)]
pub struct Stage { wanted: bool, frame: Vec<Sheet>, points: Vec<Point>, locked: bool, light: Option<Light>, looked: Option<Instant> }

/// What stands between the desktop and somebody who looks at it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen { Open, Locked, Dark }

/// While this lives the desktop does not switch the screen off. It hangs on something that is never shown.
struct Light { surface: WlSurface, inhibitor: ZwpIdleInhibitorV1 }

impl Drop for Light { fn drop(&mut self) { self.inhibitor.destroy(); self.surface.destroy(); } }

/// Something small above all windows. It lets clicks through to what lies under it.
struct Sheet { surface: WlSurface, layer: ZwlrLayerSurfaceV1, buffer: Option<WlBuffer>, colour: u32, output: u32 }

/// `asked` while it waits to be told that it has been drawn.
struct Point { sheet: Sheet, asked: bool, drawn: Option<Instant> }

/// Goes with the question whether this surface has been drawn.
pub struct Drawn(ObjectId);

impl Point {
    fn ask(&mut self, qh: &QueueHandle<State>) {
        // Before it has a picture of its own there is nothing to draw. That one brings the question along.
        if self.asked || self.sheet.buffer.is_none() { return; }
        self.sheet.surface.frame(qh, Drawn(self.sheet.surface.id()));
        self.sheet.surface.commit();
        self.asked = true;
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        self.layer.destroy();
        self.surface.destroy();
        if let Some(b) = self.buffer.take() { b.destroy(); }
    }
}

impl Sheet {
    /// Zero as a size means from edge to edge.
    fn new(state: &State, qh: &QueueHandle<State>, colour: u32, anchor: Anchor, (w, h): (u32, u32), margin: i32) -> Option<Self> {
        let (shell, output) = (state.tools.layers.as_ref()?, state.screen()?);
        let surface = state.tools.compositor.create_surface(qh, ());
        let layer = shell.get_layer_surface(&surface, Some(&output.wl), Layer::Overlay, "orion-dive".into(), qh, ());
        layer.set_anchor(anchor);
        layer.set_size(w, h);
        layer.set_margin(margin, 0, margin, 0);
        // Panels keep their place and do not push it aside.
        layer.set_exclusive_zone(-1);
        let nothing = state.tools.compositor.create_region(qh, ());
        surface.set_input_region(Some(&nothing));
        nothing.destroy();
        surface.commit();
        Some(Self { surface, layer, buffer: None, colour, output: output.name })
    }

    fn paint(&mut self, shm: &WlShm, (w, h): (u32, u32), qh: &QueueHandle<State>) -> Result<()> {
        let mut file = File::from(memfd_create("orion-dive frame", MemfdFlags::CLOEXEC)?);
        file.write_all(&self.colour.to_le_bytes().repeat((w * h) as usize))?;
        let pool = shm.create_pool(file.as_fd(), (w * h * 4) as i32, qh, ());
        let buffer = pool.create_buffer(0, w as i32, h as i32, (w * 4) as i32, Format::Argb8888, qh, ());
        pool.destroy();
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface.damage_buffer(0, 0, w as i32, h as i32);
        self.surface.commit();
        if let Some(old) = self.buffer.replace(buffer) { old.destroy(); }
        Ok(())
    }
}

impl Stage {
    /// Puts everything where it belongs on the present screen.
    pub fn arrange(state: &mut State, qh: &QueueHandle<State>) {
        let screen = state.screen().map(|o| o.name);
        if state.stage.points.iter().any(|p| Some(p.sheet.output) != screen) { state.stage.points.clear(); state.stage.locked = false; }
        if state.stage.wanted && !state.stage.frame.is_empty() && state.stage.frame.iter().all(|s| Some(s.output) == screen) { return; }
        state.stage.frame.clear();
        if !state.stage.wanted { return; }
        let (all, across, along) = (Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right, (0, THICK), (THICK, 0));
        let bars = [(Anchor::Bottom, across, 0), (Anchor::Top, across, 0), (Anchor::Right, along, THICK), (Anchor::Left, along, THICK)];
        state.stage.frame = bars.into_iter().filter_map(|(away, size, margin)| Sheet::new(state, qh, COLOUR, all & !away, size, margin as i32)).collect();
    }

    /// How long ago a point was drawn last.
    fn age(&self) -> Option<Duration> { self.points.iter().filter_map(|p| p.drawn).max().map(|t| t.elapsed()) }

    fn drawn_since(&self, start: Instant) -> bool { self.points.iter().any(|p| p.drawn.is_some_and(|t| t >= start)) }
}

/// The frame can be seen in the pictures as well. No desktop with these protocols has a way to leave it out.
pub fn frame(wire: &Wire, on: bool) -> Result<()> {
    let mut state = wire.state();
    state.stage.wanted = on;
    Stage::arrange(&mut state, &wire.qh);
    drop(state);
    wire.flush()
}

/// Whether the desktop can be seen. While somebody keeps asking there is nearly always an answer already.
pub fn look(wire: &Wire) -> Seen {
    let start = Instant::now();
    let quick = wire.wait(DOUBT, |state| {
        if state.tools.layers.is_none() || state.screen().is_none() { return Some(Seen::Open); }
        if state.eye.is_refused(start) { return Some(Seen::Dark); }
        let age = state.stage.age();
        if age.is_some_and(|t| t < FRESH / 2) { return Some(Seen::Open); }
        match state.stage.points.last_mut() { Some(p) => p.ask(&wire.qh), None => state.add_point(&wire.qh) }
        let _ = wire.flush();
        if age.is_some_and(|t| t < FRESH) { return Some(Seen::Open); }
        state.stage.locked.then_some(Seen::Locked)
    });
    quick.unwrap_or_else(|| doubt(wire, start))
}

/// A menu can cover the point as well. A new one lies above everything but a lock. Once the compositor has drawn a picture without it, there is no doubt left.
fn doubt(wire: &Wire, start: Instant) -> Seen {
    wire.state().add_point(&wire.qh);
    let _ = wire.flush();
    let mut goal = None;
    let answer = wire.wait(PATIENCE / 3, |state| {
        if state.stage.drawn_since(start) || state.stage.points.is_empty() { return Some(Seen::Open); }
        // Nothing is drawn on a screen that is switched off either, but that is no lock.
        if state.eye.is_refused(start) { return Some(Seen::Dark); }
        if state.stage.points.last().is_some_and(|p| p.asked) && *goal.get_or_insert_with(|| state.eye.pictures_from_now(1)) <= state.eye.pictures { return Some(Seen::Locked); }
        state.ask(Errand::Probe, &wire.qh);
        let _ = wire.flush();
        None
    });
    if answer != Some(Seen::Locked) { return answer.unwrap_or(Seen::Open); }
    // The word that the point was drawn comes right after the picture.
    let _ = wire.settle();
    let mut state = wire.state();
    state.stage.locked = !state.stage.drawn_since(start) && !state.stage.points.is_empty();
    if state.stage.locked { Seen::Locked } else { Seen::Open }
}

impl State {
    /// While somebody looks from elsewhere the screen stays lit, because these desktops have no picture of a dark one. Tells whether that is new.
    pub fn looked_at(&mut self, qh: &QueueHandle<Self>) -> bool {
        self.stage.looked = Some(Instant::now());
        if self.stage.light.is_some() || self.idle.deafened(self.tools.idle.as_ref()) { return false; }
        let Some(lights) = &self.tools.light else { return false };
        let surface = self.tools.compositor.create_surface(qh, ());
        self.stage.light = Some(Light { inhibitor: lights.create_inhibitor(&surface, qh, ()), surface });
        true
    }

    /// When nobody looks any more nothing is left here, also not the point: a film that fills the screen is shown with less work when nothing lies above it.
    /// Tells how long that can still wait.
    pub fn clear_away(&mut self) -> Option<Duration> {
        let left = LINGER.saturating_sub(self.stage.looked?.elapsed());
        if !left.is_zero() { return Some(left); }
        self.stage.points.clear();
        (self.stage.light, self.stage.locked, self.stage.looked) = (None, false, None);
        None
    }

    /// Gives the compositor something to draw that nobody can see.
    pub fn push(&mut self, qh: &QueueHandle<Self>) {
        match self.stage.points.last().and_then(|p| Some((&p.sheet.surface, p.sheet.buffer.as_ref()?))) {
            Some((surface, buffer)) => { surface.attach(Some(buffer), 0, 0); surface.damage_buffer(0, 0, 1, 1); surface.commit(); }
            None => self.add_point(qh),
        }
    }

    fn add_point(&mut self, qh: &QueueHandle<Self>) {
        if let Some(sheet) = Sheet::new(self, qh, 0, Anchor::Top | Anchor::Left, (1, 1), 0) { self.stage.points.push(Point { sheet, asked: false, drawn: None }); }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(state: &mut Self, layer: &ZwlrLayerSurfaceV1, event: zwlr_layer_surface_v1::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                layer.ack_configure(serial);
                if state.probed(layer, &event, qh) { return; }
                let shm = state.tools.shm.clone();
                let stage = &mut state.stage;
                let sheet = if let Some(p) = stage.points.iter_mut().find(|p| p.sheet.layer.id() == layer.id()) {
                    if !std::mem::replace(&mut p.asked, true) { p.sheet.surface.frame(qh, Drawn(p.sheet.surface.id())); }
                    &mut p.sheet
                } else if let Some(s) = stage.frame.iter_mut().find(|s| s.layer.id() == layer.id()) { s } else { return };
                if let Err(e) = sheet.paint(&shm, (width.max(1), height.max(1)), qh) { eprintln!("the frame cannot be drawn: {e:#}"); }
            }
            zwlr_layer_surface_v1::Event::Closed => { state.stage.frame.retain(|s| s.layer.id() != layer.id()); state.stage.points.retain(|p| p.sheet.layer.id() != layer.id()); }
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, Drawn> for State {
    fn event(state: &mut Self, _: &WlCallback, event: wl_callback::Event, of: &Drawn, _: &Connection, _: &QueueHandle<Self>) {
        let wl_callback::Event::Done { .. } = event else { return };
        let Some(i) = state.stage.points.iter().position(|p| p.sheet.surface.id() == of.0) else { return };
        let point = &mut state.stage.points[i];
        (point.asked, point.drawn, state.stage.locked) = (false, Some(Instant::now()), false);
        // The older ones have done their work.
        state.stage.points.drain(..i);
    }
}
