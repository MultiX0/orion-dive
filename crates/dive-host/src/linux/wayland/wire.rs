//! The line to the compositor. One thread hears everything it says and keeps it in a `State`. All others read that, or wait until something stands in it.

use std::{io::ErrorKind, os::fd::AsFd, sync::{Arc, Condvar, Mutex, MutexGuard}, time::{Duration, Instant}};

use anyhow::{Context, Result, bail};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use wayland_client::{
    Connection, Dispatch, DispatchError, EventQueue, Proxy, QueueHandle, WEnum, backend::WaylandError, delegate_noop,
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer, wl_callback::{self, WlCallback}, wl_compositor::WlCompositor, wl_output::{self, Transform, WlOutput}, wl_region::WlRegion,
        wl_registry::{self, WlRegistry}, wl_seat::WlSeat, wl_shm::WlShm, wl_shm_pool::WlShmPool, wl_surface::WlSurface,
    },
};
use wayland_protocols::{
    ext::{
        foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1,
        idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1,
        image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1,
    },
    wp::idle_inhibit::zv1::client::{zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1},
    xdg::{shell::client::xdg_wm_base::XdgWmBase, xdg_output::zv1::client::{zxdg_output_manager_v1::ZxdgOutputManagerV1, zxdg_output_v1::{self, ZxdgOutputV1}}},
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1};
use wayland_protocols_wlr::{
    foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1,
    layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1,
    screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
    virtual_pointer::v1::client::{zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1},
};

use super::{super::lock, hands::Idle, place::Probe, portrait::{Name, Sitting}, screen::Eye, stage::Stage, windows::Tops};
use crate::{Impossible, Rect, Touch};

/// A compositor that needs longer than this for an answer hangs.
pub const PATIENCE: Duration = Duration::from_secs(3);

pub type Listener = Arc<dyn Fn(Touch) + Send + Sync>;

/// What the compositor offers. Not every one has what may be missing here.
#[derive(Clone)]
pub struct Tools {
    pub compositor: WlCompositor,
    pub shm: WlShm,
    pub seat: WlSeat,
    pub pictures: ZwlrScreencopyManagerV1,
    pub pointers: ZwlrVirtualPointerManagerV1,
    pub keyboards: ZwpVirtualKeyboardManagerV1,
    pub tops: Option<ZwlrForeignToplevelManagerV1>,
    pub layers: Option<ZwlrLayerShellV1>,
    pub places: Option<ZxdgOutputManagerV1>,
    pub base: Option<XdgWmBase>,
    pub idle: Option<ExtIdleNotifierV1>,
    pub light: Option<ZwpIdleInhibitManagerV1>,
    /// Pictures of single windows.
    pub sources: Option<ExtForeignToplevelImageCaptureSourceManagerV1>,
    pub copies: Option<ExtImageCopyCaptureManagerV1>,
}

impl Tools {
    fn new(globals: &GlobalList, qh: &QueueHandle<State>) -> Result<Self> {
        // From now on it tells the names that the windows have for `sources`. Nothing else is asked of it.
        let _: Result<ExtForeignToplevelListV1, _> = globals.bind(qh, 1..=1, ());
        Ok(Self {
            // Without these three nothing can be seen or done. Such a desktop can still have a portal.
            pictures: globals.bind(qh, 3..=3, ()).context(Impossible::NoPortal)?,
            pointers: globals.bind(qh, 2..=2, ()).context(Impossible::NoPortal)?,
            keyboards: globals.bind(qh, 1..=1, ()).context(Impossible::NoPortal)?,
            compositor: globals.bind(qh, 4..=6, ())?,
            shm: globals.bind(qh, 1..=1, ())?,
            seat: globals.bind(qh, 1..=7, ()).context("the desktop has no seat for input")?,
            tops: globals.bind(qh, 1..=3, ()).ok(),
            layers: globals.bind(qh, 1..=4, ()).ok(),
            places: globals.bind(qh, 1..=3, ()).ok(),
            base: globals.bind(qh, 1..=2, ()).ok(),
            idle: globals.bind(qh, 1..=2, ()).ok(),
            light: globals.bind(qh, 1..=1, ()).ok(),
            sources: globals.bind(qh, 1..=1, ()).ok(),
            copies: globals.bind(qh, 1..=1, ()).ok(),
        })
    }
}

/// Everything the compositor has told so far.
pub struct State {
    pub tools: Tools,
    outputs: Vec<Output>,
    pub tops: Tops,
    pub names: Vec<Name>,
    pub sitting: Option<Sitting>,
    pub eye: Eye,
    pub stage: Stage,
    pub probes: Vec<Probe>,
    pub idle: Idle,
    /// Questions that only want to know whether everything before them is done.
    asked: u64,
    answered: u64,
    /// The desktop has ended, or this program is through with it.
    pub gone: bool,
}

impl State {
    /// The screen that is shown. With several it is the one in the corner where counting begins.
    pub fn screen(&self) -> Option<&Output> { self.outputs.iter().filter(|o| o.mode != (0, 0)).min_by_key(|o| (o.at != (0, 0), o.name)) }

    pub fn screens(&self) -> usize { self.outputs.len() }

    /// Around all screens, in the units that they are laid out in.
    pub fn layout(&self) -> Rect {
        let all = || self.outputs.iter().filter(|o| o.mode != (0, 0));
        let (x, y) = (all().map(|o| o.at.0).min().unwrap_or(0), all().map(|o| o.at.1).min().unwrap_or(0));
        let (right, below) = (all().map(|o| o.at.0 + o.logical().0).max().unwrap_or(1), all().map(|o| o.at.1 + o.logical().1).max().unwrap_or(1));
        Rect { x, y, w: (right - x).max(1), h: (below - y).max(1) }
    }

    /// Whether everything before this mark is done and heard.
    pub fn heard(&self, mark: u64) -> bool { self.answered >= mark }

    fn add_output(&mut self, registry: &WlRegistry, name: u32, version: u32, qh: &QueueHandle<Self>) {
        let wl: WlOutput = registry.bind(name, version.min(4), qh, name);
        let xdg = self.tools.places.as_ref().map(|p| p.get_xdg_output(&wl, qh, name));
        self.outputs.push(Output { name, wl, xdg, at: (0, 0), mode: (0, 0), round: Duration::from_micros(16_667), factor: 1, transform: Transform::Normal, logical: None });
    }

    fn output(&mut self, name: u32) -> Option<&mut Output> { self.outputs.iter_mut().find(|o| o.name == name) }

    /// Something about the screens is different now.
    fn arrange(&mut self, qh: &QueueHandle<Self>) {
        self.eye.forget();
        Stage::arrange(self, qh);
    }
}

pub struct Output {
    pub name: u32,
    pub wl: WlOutput,
    xdg: Option<ZxdgOutputV1>,
    /// The corner in the units of the layout.
    pub at: (i32, i32),
    /// In real pixels, before it is turned.
    mode: (i32, i32),
    /// How long the screen shows one picture at least.
    pub round: Duration,
    factor: i32,
    pub transform: Transform,
    logical: Option<(i32, i32)>,
}

impl Output {
    /// Real pixels, the way up as people see them.
    pub fn size(&self) -> (i32, i32) { if sideways(self.transform) { (self.mode.1, self.mode.0) } else { self.mode } }

    /// The size in the units that windows are laid out in.
    pub fn logical(&self) -> (i32, i32) { self.logical.unwrap_or_else(|| { let (w, h) = self.size(); (w / self.factor.max(1), h / self.factor.max(1)) }) }

    /// Real pixels for one unit of the layout.
    pub fn scale(&self) -> f64 { self.size().0 as f64 / self.logical().0.max(1) as f64 }
}

pub fn sideways(t: Transform) -> bool { matches!(t, Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270) }

struct Inner { state: Mutex<State>, bell: Condvar, listener: Mutex<Option<Listener>> }

pub struct Wire { conn: Connection, pub qh: QueueHandle<State>, pub tools: Tools, inner: Arc<Inner> }

impl Wire {
    pub fn new() -> Result<Self> {
        let conn = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let tools = Tools::new(&globals, &qh)?;
        let mut state = State {
            tools: tools.clone(), outputs: Vec::new(), tops: Tops::default(), names: Vec::new(), sitting: None, eye: Eye::default(), stage: Stage::default(), probes: Vec::new(), idle: Idle::default(), asked: 0, answered: 0, gone: false,
        };
        for g in globals.contents().clone_list().iter().filter(|g| g.interface == "wl_output") { state.add_output(globals.registry(), g.name, g.version, &qh); }
        // The first round brings the screens and the windows, the second what they say about themselves.
        for _ in 0..2 { queue.roundtrip(&mut state)?; }
        let inner = Arc::new(Inner { state: Mutex::new(state), bell: Condvar::new(), listener: Mutex::new(None) });
        let (ears, line) = (inner.clone(), conn.clone());
        std::thread::Builder::new().name("wayland".into()).spawn(move || {
            if let Err(e) = hear(&line, &mut queue, &ears) { eprintln!("the desktop does not answer any more: {e:#}"); }
            lock(&ears.state).gone = true;
            ears.bell.notify_all();
            let listener = lock(&ears.listener).take();
            if let Some(f) = listener { f(Touch::Gone); }
        })?;
        Ok(Self { conn, qh, tools, inner })
    }

    pub fn state(&self) -> MutexGuard<'_, State> { lock(&self.inner.state) }

    /// `f` hears about people at the computer, and about the end of the desktop.
    pub fn listen(&self, f: Listener) { *lock(&self.inner.listener) = Some(f); }

    /// Hands over what was asked for. A compositor that is busy gets it a little later.
    pub fn flush(&self) -> Result<()> { patient(self.conn.flush()).context("the desktop has ended") }

    /// Waits until `look` finds something.
    pub fn wait<T>(&self, limit: Duration, mut look: impl FnMut(&mut State) -> Option<T>) -> Option<T> {
        let until = Instant::now() + limit;
        let mut state = self.state();
        loop {
            if let Some(found) = look(&mut state) { return Some(found); }
            let left = until.checked_duration_since(Instant::now()).filter(|_| !state.gone)?;
            state = self.inner.bell.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Asks for a sign when everything before it is done. `settle` waits for the sign.
    pub fn mark(&self) -> Result<u64> {
        let mark = {
            let mut state = self.state();
            if state.gone { bail!("the desktop has ended"); }
            state.asked += 1;
            // Under the lock, so that the signs come back in the order of their numbers.
            self.conn.display().sync(&self.qh, state.asked);
            state.asked
        };
        self.flush()?;
        Ok(mark)
    }

    /// Waits until the compositor has done everything it was asked, and what it said about it has been heard.
    pub fn settle(&self) -> Result<()> {
        let mark = self.mark()?;
        self.wait(PATIENCE, |s| s.heard(mark).then_some(())).context("the desktop does not answer")
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        lock(&self.inner.listener).take();
        self.state().gone = true;
        // The answer wakes the thread, and it goes.
        self.conn.display().sync(&self.qh, 0);
        let _ = self.conn.flush();
    }
}

fn patient(sent: Result<(), WaylandError>) -> Result<(), WaylandError> {
    match sent { Err(WaylandError::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(()), r => r }
}

fn hear(conn: &Connection, queue: &mut EventQueue<State>, inner: &Inner) -> Result<()> {
    loop {
        let (hands, rest) = {
            let mut state = lock(&inner.state);
            match queue.dispatch_pending(&mut state) {
                Ok(_) => {}
                // An answer that this version of the protocol does not know is no reason to stop.
                Err(DispatchError::BadMessage { interface, opcode, .. }) => eprintln!("the desktop said something strange about {interface}: {opcode}"),
                Err(DispatchError::Backend(e)) => return Err(e.into()),
            }
            if state.gone { return Ok(()); }
            state.go_on(&queue.handle());
            let rest = [state.idle.rest(), state.clear_away()].into_iter().flatten().min();
            (state.idle.take(), rest)
        };
        inner.bell.notify_all();
        if hands {
            let listener = lock(&inner.listener).clone();
            if let Some(f) = listener { f(Touch::Hands); }
        }
        let left = conn.flush();
        let busy = matches!(&left, Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock);
        patient(left)?;
        let Some(guard) = queue.prepare_read() else { continue };
        let limit = busy.then_some(Duration::from_millis(20)).into_iter().chain(rest).min().map(|d| Timespec { tv_sec: d.as_secs() as _, tv_nsec: d.subsec_nanos() as _ });
        let ready = poll(&mut [PollFd::new(&guard.connection_fd().as_fd(), PollFlags::IN)], limit.as_ref());
        match ready { Ok(0) | Err(rustix::io::Errno::INTR) => continue, r => { r?; } }
        patient(guard.read().map(|_| ()))?;
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(state: &mut Self, registry: &WlRegistry, event: wl_registry::Event, _: &GlobalListContents, _: &Connection, qh: &QueueHandle<Self>) {
        match event {
            wl_registry::Event::Global { name, interface, version } if interface == "wl_output" => state.add_output(registry, name, version, qh),
            wl_registry::Event::GlobalRemove { name } => {
                let Some(i) = state.outputs.iter().position(|o| o.name == name) else { return };
                let old = state.outputs.remove(i);
                if let Some(xdg) = old.xdg { xdg.destroy(); }
                if old.wl.version() >= 3 { old.wl.release(); }
                state.arrange(qh);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, u32> for State {
    fn event(state: &mut Self, _: &WlOutput, event: wl_output::Event, name: &u32, _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_output::Event::Done = event { return state.arrange(qh); }
        let Some(o) = state.output(*name) else { return };
        match event {
            wl_output::Event::Geometry { x, y, transform, .. } => { o.at = (x, y); if let WEnum::Value(t) = transform { o.transform = t; } }
            wl_output::Event::Mode { flags: WEnum::Value(f), width, height, refresh } if f.contains(wl_output::Mode::Current) => {
                o.mode = (width, height);
                if refresh > 0 { o.round = Duration::from_micros(1_000_000_000 / refresh as u64); }
            }
            wl_output::Event::Scale { factor } => o.factor = factor,
            _ => {}
        }
    }
}

impl Dispatch<ZxdgOutputV1, u32> for State {
    fn event(state: &mut Self, _: &ZxdgOutputV1, event: zxdg_output_v1::Event, name: &u32, _: &Connection, _: &QueueHandle<Self>) {
        let Some(o) = state.output(*name) else { return };
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => o.at = (x, y),
            zxdg_output_v1::Event::LogicalSize { width, height } if width > 0 && height > 0 => o.logical = Some((width, height)),
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, u64> for State {
    fn event(state: &mut Self, _: &WlCallback, event: wl_callback::Event, mark: &u64, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_callback::Event::Done { .. } = event { state.answered = state.answered.max(*mark); state.idle.reached(*mark); }
    }
}

// These say nothing that matters here.
delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlRegion);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore ZwlrScreencopyManagerV1);
delegate_noop!(State: ignore ZwlrVirtualPointerManagerV1);
delegate_noop!(State: ignore ZwlrVirtualPointerV1);
delegate_noop!(State: ignore ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ignore ZwpVirtualKeyboardV1);
delegate_noop!(State: ignore ZwlrLayerShellV1);
delegate_noop!(State: ignore ZxdgOutputManagerV1);
delegate_noop!(State: ignore ExtIdleNotifierV1);
delegate_noop!(State: ignore ZwpIdleInhibitManagerV1);
delegate_noop!(State: ignore ZwpIdleInhibitorV1);
