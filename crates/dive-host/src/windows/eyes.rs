//! The newest picture of the screen, kept by a thread of its own while somebody looks.
//!
//! The graphics driver tells when and where something changed, so a still screen costs nothing. Where it does not,
//! as in remote sessions and on some virtual machines, the screen is read again and again.

use std::{
    ffi::c_void, ptr::null_mut, sync::{Arc, Condvar, Mutex, PoisonError, atomic::{AtomicBool, AtomicU64, Ordering}},
    thread::{JoinHandle, sleep}, time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
            DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
        },
        Foundation::{E_ACCESSDENIED, HMODULE, POINT, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::{
                D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_FLAG, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
                D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
            },
            Dxgi::{
                Common::{
                    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_MODE_ROTATION_ROTATE90, DXGI_MODE_ROTATION_ROTATE180,
                    DXGI_MODE_ROTATION_ROTATE270, DXGI_SAMPLE_DESC,
                },
                CreateDXGIFactory1, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_INVALID_CALL, DXGI_ERROR_NOT_FOUND, DXGI_ERROR_SESSION_DISCONNECTED,
                DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_MOVE_RECT, IDXGIFactory1, IDXGIOutput1, IDXGIOutput5, IDXGIOutput6, IDXGIOutputDuplication,
            },
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, MONITOR_DEFAULTTOPRIMARY,
                MonitorFromPoint, ReleaseDC, SRCCOPY, SelectObject,
            },
        },
        System::{Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState}, SystemInformation::GetTickCount},
        UI::{
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetCursorInfo, GetCursorPos, GetSystemMetrics, SM_REMOTESESSION},
        },
    },
    core::Interface,
};

use super::{Pixels, input, lock, obstacle, pixels::{self, Piece, Turn}, power, screen};
use crate::{Closed, Frame};

/// After this time without a question the changes are left to gather in the driver.
const NAP: Duration = Duration::from_secs(2);
/// And after this one everything is given back.
const REST: Duration = Duration::from_secs(60);
/// The time between two pictures while the screen moves.
const PACE: Duration = Duration::from_millis(12);
/// The time between two readings where the driver does not help.
const QUICK: Duration = Duration::from_millis(33);
const SLOW: Duration = Duration::from_millis(200);
/// How long a question waits for the screen to come back, for example after the resolution has changed.
const PATIENCE: Duration = Duration::from_millis(2500);
/// A trouble that has lasted this long is told at once.
const KNOWN: Duration = Duration::from_millis(1000);
/// How often to ask whether the computer is locked.
const LATELY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Eyes { shared: Arc<Shared> }

#[derive(Default)]
struct Shared { state: Mutex<State>, news: Condvar, life: Mutex<Life>, changes: AtomicU64, napping: AtomicBool, end: AtomicBool }

#[derive(Default)]
struct Life { running: bool, asked: Option<Instant>, thread: Option<JoinHandle<()>> }

enum Trouble { Closed(Closed), Other(String) }

impl From<anyhow::Error> for Trouble {
    fn from(e: anyhow::Error) -> Self { e.downcast().map_or_else(|e| Trouble::Other(format!("{e:#}")), Trouble::Closed) }
}

#[derive(Default)]
struct State {
    picture: Option<Frame>,
    /// The picture follows the screen by itself. Otherwise `taken` says how old it is.
    live: bool,
    taken: Option<Instant>,
    wanted: bool,
    trouble: Option<(Trouble, Instant)>,
}

impl Eyes {
    pub fn changes(&self) -> u64 {
        let _ = self.wake();
        self.shared.changes.load(Ordering::Acquire)
    }

    pub fn look(&self) -> Result<Frame> {
        let start = Instant::now();
        self.wake()?;
        let mut state = lock(&self.shared.state);
        state.wanted = true;
        self.shared.news.notify_all();
        loop {
            if let Some(p) = &state.picture && (state.live || state.taken.is_some_and(|t| t >= start)) { return Ok(p.clone()); }
            match &state.trouble {
                Some((Trouble::Closed(Closed::Locked), _)) => bail!(Closed::Locked),
                Some((Trouble::Closed(c), since)) if since.elapsed() > KNOWN => bail!(*c),
                Some((Trouble::Other(text), since)) if since.elapsed() > KNOWN => bail!("{text}"),
                _ => {}
            }
            if start.elapsed() > PATIENCE { bail!("the screen gives no picture"); }
            state = self.shared.news.wait_timeout(state, Duration::from_millis(100)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    fn wake(&self) -> Result<()> {
        let mut life = lock(&self.shared.life);
        life.asked = Some(Instant::now());
        if !life.running || life.thread.as_ref().is_none_or(JoinHandle::is_finished) {
            let shared = self.shared.clone();
            life.thread = Some(std::thread::Builder::new().name("eyes".into()).spawn(move || run(&shared)).context("the picture thread did not start")?);
            life.running = true;
        }
        drop(life);
        if self.shared.napping.load(Ordering::Acquire) { self.shared.ring(); }
        Ok(())
    }
}

impl Drop for Eyes {
    fn drop(&mut self) {
        self.shared.end.store(true, Ordering::Release);
        self.shared.ring();
        let thread = lock(&self.shared.life).thread.take();
        // Only one part of a program may follow a screen, so the next one must not start before this one has let go.
        if let Some(t) = thread { let _ = t.join(); }
    }
}

impl Shared {
    fn ring(&self) { drop(lock(&self.state)); self.news.notify_all(); }

    fn asked_within(&self, time: Duration) -> bool { lock(&self.life).asked.is_some_and(|t| t.elapsed() < time) }

    fn in_use(&self) -> bool { !self.end.load(Ordering::Acquire) && self.asked_within(REST) }

    /// Waits while nobody asks. Says whether it did.
    fn nap(&self) -> bool {
        if self.asked_within(NAP) { return false; }
        self.napping.store(true, Ordering::Release);
        let mut state = lock(&self.state);
        state.live = false;
        while !self.asked_within(NAP) && self.in_use() { state = self.news.wait_timeout(state, Duration::from_millis(500)).unwrap_or_else(PoisonError::into_inner).0; }
        self.napping.store(false, Ordering::Release);
        true
    }

    /// Waits until somebody wants a new picture, at most this long.
    fn pause(&self, time: Duration) {
        let idle = |s: &mut State| !s.wanted && !self.end.load(Ordering::Acquire);
        self.news.wait_timeout_while(lock(&self.state), time, idle).unwrap_or_else(PoisonError::into_inner).0.wanted = false;
    }

    fn grown(&self) { self.changes.fetch_add(1, Ordering::Release); }

    fn trouble(&self, why: Trouble) {
        let mut state = lock(&self.state);
        let since = match &state.trouble { Some((_, since)) => *since, None => { self.grown(); Instant::now() } };
        // An old picture would be taken for what is on the screen now.
        *state = State { trouble: Some((why, since)), ..Default::default() };
        self.news.notify_all();
    }

    /// The picture is up to date and stays so by itself.
    fn is_live(&self) {
        let mut state = lock(&self.state);
        (state.live, state.trouble) = (true, None);
        self.news.notify_all();
    }

    fn lost(&self) { lock(&self.state).live = false; }
}

fn run(shared: &Shared) {
    let _pixels = Pixels::real();
    loop {
        watch(shared);
        let mut life = lock(&shared.life);
        if shared.end.load(Ordering::Acquire) || life.asked.is_none_or(|t| t.elapsed() >= REST) { life.running = false; return; }
    }
}

fn watch(shared: &Shared) {
    const FIRST: Duration = Duration::from_secs(10);
    let _light = Light::on();
    let (mut canvas, mut limit, mut losses) = (Canvas::default(), FIRST, 0);
    while shared.in_use() {
        // In remote sessions the driver falls silent after a few pictures.
        if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 { poll(shared, &mut canvas, FIRST); continue; }
        let start = Instant::now();
        let Err(e) = Driver::open().and_then(|mut d| d.follow(shared, &mut canvas)) else { break };
        shared.lost();
        if start.elapsed() > FIRST { (limit, losses) = (FIRST, 0); }
        losses += 1;
        // After a change of the resolution, a full screen program or the lock screen everything has to be opened again.
        let passing = [DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_SESSION_DISCONNECTED, DXGI_ERROR_INVALID_CALL].contains(&e.code());
        if passing && losses < 8 { sleep(Duration::from_millis(20 * losses)); continue; }
        // The desktop of the lock screen and the permission dialog is out of reach for both ways, and it goes away by itself.
        if e.code() == E_ACCESSDENIED && limit == FIRST {
            if poll(shared, &mut canvas, Duration::from_millis(300)) { limit *= 2; }
            continue;
        }
        eprintln!("the graphics driver does not hand out the screen, so it is read the slow way: {e}");
        poll(shared, &mut canvas, limit);
        (limit, losses) = ((limit * 2).min(Duration::from_secs(300)), 0);
    }
    *lock(&shared.state) = State::default();
    // Whoever comes back later finds a new picture.
    shared.grown();
}

/// Reads the screen again and again. Says whether that worked.
fn poll(shared: &Shared, canvas: &mut Canvas, limit: Duration) -> bool {
    let (start, mut pause, mut seen) = (Instant::now(), QUICK, false);
    while shared.in_use() && start.elapsed() < limit {
        shared.nap();
        let begun = Instant::now();
        match power::unlocked(LATELY).and_then(|()| canvas.show(shared, begun)) {
            Ok(changed) => { seen = true; pause = if changed { QUICK } else { (pause * 3 / 2).min(SLOW) }; }
            Err(e) => { shared.trouble(e.into()); pause = SLOW; }
        }
        // At most half of one processor core.
        shared.pause(pause.max(begun.elapsed()));
    }
    seen
}

/// Keeps the screen on while somebody looks, and wakes it when it has gone dark.
struct Light;

impl Light {
    fn on() -> Self {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED) };
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let quiet = if unsafe { GetLastInputInfo(&mut last) }.as_bool() { unsafe { GetTickCount() }.wrapping_sub(last.dwTime) } else { 0 };
        if quiet > 60_000 { input::nudge(); }
        Self
    }
}

impl Drop for Light {
    fn drop(&mut self) { unsafe { SetThreadExecutionState(ES_CONTINUOUS) }; }
}

/// The screen as the graphics driver hands it out.
struct Driver {
    device: ID3D11Device, context: ID3D11DeviceContext, screen: IDXGIOutputDuplication, turn: Turn,
    /// For pictures with a wide range of brightness.
    tones: Option<Vec<u8>>,
    staging: Option<(ID3D11Texture2D, D3D11_TEXTURE2D_DESC)>,
    /// The pointer comes beside the picture.
    apart: bool,
}

/// The driver gathers changes while a picture is held, which is cheaper than letting it go at once.
struct Held(IDXGIOutputDuplication);

impl Drop for Held {
    fn drop(&mut self) { let _ = unsafe { self.0.ReleaseFrame() }; }
}

impl Driver {
    fn open() -> windows::core::Result<Self> {
        unsafe {
            let first = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            for adapter in (0..).map_while(|i| factory.EnumAdapters1(i).ok()) {
                for output in (0..).map_while(|i| adapter.EnumOutputs(i).ok()) {
                    let about = output.GetDesc()?;
                    if about.Monitor != first { continue; }
                    // The device has to live on the chip that drives this screen. In laptops with two chips the other one refuses.
                    let (mut device, mut context) = (None, None);
                    D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
                    let (Some(device), Some(context)) = (device, context) else { break };
                    let bright = output.cast::<IDXGIOutput6>().and_then(|o| o.GetDesc1()).is_ok_and(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020);
                    let formats = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM];
                    let wide = if bright { output.cast::<IDXGIOutput5>().and_then(|o| o.DuplicateOutput1(&device, 0, &formats)).ok() } else { None };
                    let tones = wide.as_ref().map(|_| pixels::tones(white(&about.DeviceName).unwrap_or(1.0)));
                    let screen = match wide { Some(s) => s, None => output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)? };
                    let turn = match screen.GetDesc().Rotation {
                        DXGI_MODE_ROTATION_ROTATE90 => Turn::Quarter, DXGI_MODE_ROTATION_ROTATE180 => Turn::Half, DXGI_MODE_ROTATION_ROTATE270 => Turn::ThreeQuarters, _ => Turn::None,
                    };
                    return Ok(Self { device, context, screen, turn, tones, staging: None, apart: false });
                }
            }
        }
        Err(DXGI_ERROR_NOT_FOUND.into())
    }

    fn follow(&mut self, shared: &Shared, canvas: &mut Canvas) -> windows::core::Result<()> {
        let opened = Instant::now();
        // The first picture is copied whole, and later ones too from time to time, should a change ever be missed.
        let (mut shown, mut live, mut whole) = (false, false, None::<Instant>);
        let (mut painted, mut held) = (0, None);
        while shared.in_use() {
            // What has changed in the meantime may never be told, so the next picture is a new one in any case.
            if shared.nap() { (shown, live) = (false, false); }
            drop(held.take());
            if let Err(e) = power::unlocked(LATELY) {
                shared.trouble(e.into());
                (shown, live, whole) = (false, false, None);
                shared.pause(SLOW);
                continue;
            }
            let (mut info, mut resource) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match unsafe { self.screen.AcquireNextFrame(if live { 200 } else { 10 }, &mut info, &mut resource) } {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                done => { done?; held = Some(Held(self.screen.clone())); }
            }
            let begun = Instant::now();
            if info.LastMouseUpdateTime != 0 { self.apart = info.PointerPosition.Visible.as_bool(); }
            let picture = resource.filter(|_| info.LastPresentTime != 0).and_then(|r| r.cast::<ID3D11Texture2D>().ok());
            if let Some(picture) = picture {
                // Without a cursor of the graphics chip Windows paints the pointer into the picture. Only the slow way leaves it out.
                painted = if self.apart || !pointer_is_shown() { 0 } else { painted + 1 };
                if painted < 3 || canvas.show(shared, begun).is_err() {
                    let all = whole.is_none_or(|t| t.elapsed() > Duration::from_secs(1));
                    let areas = self.areas(&info, &picture, all);
                    canvas.last.clear();
                    if !areas.is_empty() { self.copy(shared, &picture, &areas)?; shared.grown(); }
                    if all { whole = Some(begun); }
                }
                (shown, live) = (true, true);
                shared.is_live();
            } else if !live {
                // A screen on which nothing moves gives no first picture.
                shown = shown || opened.elapsed() > Duration::from_millis(150) && canvas.show(shared, begun).is_ok();
                if shown { live = true; shared.is_live(); }
            }
            // The slow way takes at most half of one processor core.
            let spent = begun.elapsed();
            if held.is_some() { sleep(if painted < 3 { PACE.saturating_sub(spent) } else { PACE.max(spent) }); }
        }
        Ok(())
    }

    /// The parts of the picture that are new, as the panel has them.
    fn areas(&self, info: &DXGI_OUTDUPL_FRAME_INFO, picture: &ID3D11Texture2D, whole: bool) -> Vec<RECT> {
        let mut about = D3D11_TEXTURE2D_DESC::default();
        unsafe { picture.GetDesc(&mut about) };
        let (w, h) = (about.Width as i32, about.Height as i32);
        let all = vec![RECT { left: 0, top: 0, right: w, bottom: h }];
        if whole { return all; }
        let Some(parts) = self.parts(info) else { return all };
        let parts: Vec<RECT> = parts.into_iter().map(|r| RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(w), bottom: r.bottom.min(h) })
            .filter(|r| r.right > r.left && r.bottom > r.top).collect();
        let size: i64 = parts.iter().map(|r| (r.right - r.left) as i64 * (r.bottom - r.top) as i64).sum();
        if parts.len() > 32 || size > w as i64 * h as i64 / 2 { all } else { parts }
    }

    fn parts(&self, info: &DXGI_OUTDUPL_FRAME_INFO) -> Option<Vec<RECT>> {
        let bytes = info.TotalMetadataBufferSize as usize;
        if bytes == 0 { return None; }
        let (mut moved, mut dirty) = (vec![DXGI_OUTDUPL_MOVE_RECT::default(); bytes / size_of::<DXGI_OUTDUPL_MOVE_RECT>() + 1], vec![RECT::default(); bytes / size_of::<RECT>() + 1]);
        let (mut m, mut d) = (0, 0);
        unsafe {
            self.screen.GetFrameMoveRects(size_of_val(&moved[..]) as u32, moved.as_mut_ptr(), &mut m).ok()?;
            self.screen.GetFrameDirtyRects(size_of_val(&dirty[..]) as u32, dirty.as_mut_ptr(), &mut d).ok()?;
        }
        moved.truncate(m as usize / size_of::<DXGI_OUTDUPL_MOVE_RECT>());
        dirty.truncate(d as usize / size_of::<RECT>());
        Some(moved.into_iter().map(|m| m.DestinationRect).chain(dirty).collect())
    }

    /// Fetches parts of the picture from the graphics chip.
    fn copy(&mut self, shared: &Shared, picture: &ID3D11Texture2D, areas: &[RECT]) -> windows::core::Result<()> {
        let mut about = D3D11_TEXTURE2D_DESC::default();
        unsafe { picture.GetDesc(&mut about) };
        let (w, h) = (about.Width as usize, about.Height as usize);
        let fits = self.staging.as_ref().is_some_and(|(_, s)| (s.Width, s.Height, s.Format) == (about.Width, about.Height, about.Format));
        if !fits {
            let plain = D3D11_TEXTURE2D_DESC {
                MipLevels: 1, ArraySize: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
                ..about
            };
            let mut made = None;
            unsafe { self.device.CreateTexture2D(&plain, None, Some(&mut made))? };
            self.staging = made.map(|t| (t, plain));
        }
        let Some((staging, _)) = &self.staging else { return Err(DXGI_ERROR_DEVICE_REMOVED.into()) };
        let floats = about.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
        if floats && self.tones.is_none() { self.tones = Some(pixels::tones(1.0)); }
        let (tones, size) = if floats { (self.tones.as_deref(), 8) } else { (None, 4) };
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            for a in areas {
                let part = D3D11_BOX { left: a.left as u32, top: a.top as u32, front: 0, right: a.right as u32, bottom: a.bottom as u32, back: 1 };
                self.context.CopySubresourceRegion(staging, 0, part.left, part.top, 0, picture, 0, Some(&part));
            }
            self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        }
        let pitch = map.RowPitch as usize;
        let data = unsafe { std::slice::from_raw_parts(map.pData.cast::<u8>(), pitch * (h - 1) + w * size) };
        let (fw, fh) = if matches!(self.turn, Turn::Quarter | Turn::ThreeQuarters) { (h, w) } else { (w, h) };
        {
            let mut state = lock(&shared.state);
            if state.picture.as_ref().is_none_or(|p| (p.w as usize, p.h as usize) != (fw, fh)) { state.picture = Some(Frame { w: fw as u32, h: fh as u32, data: vec![0; fw * fh * 4] }); }
            if let Some(frame) = &mut state.picture {
                for a in areas {
                    let (x, y) = (a.left as usize, a.top as usize);
                    pixels::put(frame, self.turn, &Piece { data: &data[y * pitch + x * size..], pitch, x, y, w: (a.right - a.left) as usize, h: (a.bottom - a.top) as usize }, tones);
                }
            }
        }
        unsafe { self.context.Unmap(staging, 0) };
        Ok(())
    }
}

fn pointer_is_shown() -> bool {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    if unsafe { GetCursorInfo(&mut info) }.is_err() || info.flags != CURSOR_SHOWING { return false; }
    let (s, p) = (screen(), info.ptScreenPos);
    p.x >= s.left && p.x < s.right && p.y >= s.top && p.y < s.bottom
}

/// The light of plain white on a screen with a wide range of brightness, counted in steps of 80 nits.
fn white(device: &[u16; 32]) -> Option<f32> {
    let head = |kind, size: usize, adapter, id| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: size as u32, adapterId: adapter, id };
    let (mut p, mut m) = (0, 0);
    unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m).ok().ok()?;
        let (mut paths, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); p as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize]);
        QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut p, paths.as_mut_ptr(), &mut m, modes.as_mut_ptr(), None).ok().ok()?;
        paths.iter().take(p as usize).find_map(|path| {
            let (from, to) = (path.sourceInfo, path.targetInfo);
            let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME { header: head(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(), from.adapterId, from.id), ..Default::default() };
            if DisplayConfigGetDeviceInfo((&raw mut name).cast()) != 0 || name.viewGdiDeviceName != *device { return None; }
            let mut level = DISPLAYCONFIG_SDR_WHITE_LEVEL { header: head(DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>(), to.adapterId, to.id), ..Default::default() };
            (DisplayConfigGetDeviceInfo((&raw mut level).cast()) == 0).then_some(level.SDRWhiteLevel as f32 / 1000.0)
        })
    }
}

/// Reads the screen without the driver's help.
#[derive(Default)]
struct Canvas { paper: Option<Paper>, last: Vec<u8> }

struct Paper { dc: HDC, bitmap: HBITMAP, bits: *const u8, w: i32, h: i32 }

impl Paper {
    fn new(w: i32, h: i32) -> Result<Self> {
        // A negative height puts the first row on top.
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
        let mut bits = null_mut::<c_void>();
        unsafe {
            let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).context("no memory for the picture")?;
            let paper = Self { dc: CreateCompatibleDC(None), bitmap, bits: bits.cast(), w, h };
            if paper.dc.is_invalid() || bits.is_null() || SelectObject(paper.dc, bitmap.into()).is_invalid() { bail!("no memory for the picture"); }
            Ok(paper)
        }
    }
}

impl Drop for Paper {
    fn drop(&mut self) { unsafe { let _ = DeleteDC(self.dc); let _ = DeleteObject(self.bitmap.into()); } }
}

impl Canvas {
    /// Takes a new picture and says whether it differs from the last one.
    fn show(&mut self, shared: &Shared, begun: Instant) -> Result<bool> {
        let new = self.read()?;
        let (w, h, data) = (new.w, new.h, unsafe { std::slice::from_raw_parts(new.bits, new.w as usize * new.h as usize * 4) });
        let mut state = lock(&shared.state);
        let known = state.picture.as_ref().is_some_and(|p| (p.w, p.h) == (w as u32, h as u32));
        let changed = !known || self.last != data;
        if changed {
            if !known { state.picture = Some(Frame { w: w as u32, h: h as u32, data: vec![0; data.len()] }); }
            if let Some(p) = &mut state.picture { pixels::opaque(&mut p.data, data); }
            self.last.clear();
            self.last.extend_from_slice(data);
            shared.grown();
        }
        (state.taken, state.trouble) = (Some(begun), None);
        shared.news.notify_all();
        Ok(changed)
    }

    fn read(&mut self) -> Result<&Paper> {
        // Another desktop, such as the lock screen, would give a black picture. The pointer is out of reach then.
        if unsafe { GetCursorPos(&mut POINT::default()) }.is_err_and(|e| e.code() == E_ACCESSDENIED) { bail!(obstacle()); }
        let s = screen();
        let (w, h) = (s.right - s.left, s.bottom - s.top);
        if self.paper.as_ref().is_none_or(|p| (p.w, p.h) != (w, h)) { self.paper = Some(Paper::new(w, h)?); }
        let paper = self.paper.as_ref().context("no memory for the picture")?;
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() { bail!("the screen could not be read"); }
            let done = BitBlt(paper.dc, 0, 0, w, h, Some(screen), s.left, s.top, SRCCOPY);
            ReleaseDC(None, screen);
            done.context("the screen could not be read")?;
            let _ = GdiFlush();
        }
        Ok(paper)
    }
}
