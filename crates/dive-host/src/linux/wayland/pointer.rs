//! A mouse of our own. To the desktop it is one more device on the table.

use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use rustix::time::{ClockId, clock_gettime};
use wayland_client::protocol::wl_pointer::{Axis, AxisSource, ButtonState};
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use super::{super::lock, wire::Wire};
use crate::MouseButton;

/// The desktop tells no program where the pointer is, so this is the last place that it was sent to. Before anything is pressed it is sent there once more.
/// So a click lands where everybody has been told that it would, also when somebody has pushed the real mouse meanwhile.
pub struct Mouse { wire: Arc<Wire>, device: Mutex<Device> }

struct Device { pointer: ZwlrVirtualPointerV1, at: Option<(i32, i32)> }

/// Milliseconds on the clock that all input devices use. Programs tell a double click by them.
pub fn now() -> u32 { let t = clock_gettime(ClockId::Monotonic); (t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000) as u32 }

impl Mouse {
    /// It belongs to no screen in particular. Of one that does, sway turns the places along with the screen, and labwc does not.
    pub fn new(wire: Arc<Wire>) -> Result<Self> {
        let pointer = wire.tools.pointers.create_virtual_pointer(Some(&wire.tools.seat), &wire.qh, ());
        Ok(Self { wire, device: Mutex::new(Device { pointer, at: None }) })
    }

    /// The middle of the screen, as long as nothing was moved.
    pub fn at(&self) -> Result<(i32, i32)> {
        let (w, h) = self.wire.state().screen().context("no screen is switched on")?.size();
        let (x, y) = lock(&self.device).at.unwrap_or((w / 2, h / 2));
        Ok((x.clamp(0, w - 1), y.clamp(0, h - 1)))
    }

    pub fn move_to(&self, x: i32, y: i32) -> Result<()> {
        self.put(&mut lock(&self.device), (x, y), 0.5)?;
        self.wire.flush()
    }

    /// `inside` is the place in the point itself. The middle is the best one, because the edge could belong to the neighbour after the numbers have been rounded.
    fn put(&self, device: &mut Device, (x, y): (i32, i32), inside: f64) -> Result<()> {
        let ((w, h), at, scale, all) = {
            let s = self.wire.state();
            let o = s.screen().context("no screen is switched on")?;
            (o.size(), o.at, o.scale(), s.layout())
        };
        let (x, y) = (x.clamp(0, w - 1), y.clamp(0, h - 1));
        // Counted in small parts of the units that all screens are laid out in.
        const FINE: f64 = 1024.0;
        let place = |v: i32, at: i32, from: i32| (((at - from) as f64 + (v as f64 + inside) / scale) * FINE) as u32;
        device.pointer.motion_absolute(now(), place(x, at.0, all.x), place(y, at.1, all.y), all.w as u32 * FINE as u32, all.h as u32 * FINE as u32);
        device.pointer.frame();
        device.at = Some((x, y));
        Ok(())
    }

    /// Puts the pointer where it is said to be and hands over what is done there. `step` makes the last step a tiny one of its own: when a window has only
    /// just been entered, Xwayland knows the right place no sooner than after a step inside of it, and takes a click before that for one at the upper edge of
    /// the screen.
    fn there(&self, step: bool, act: impl FnOnce(&ZwlrVirtualPointerV1)) -> Result<()> {
        let at = self.at()?;
        let mut device = lock(&self.device);
        if step { self.put(&mut device, at, 0.25)?; }
        self.put(&mut device, at, 0.5)?;
        act(&device.pointer);
        self.wire.flush()
    }

    /// A sign of life that moves nothing.
    pub fn nudge(&self) -> Result<()> {
        let device = lock(&self.device);
        device.pointer.motion(now(), 0.0, 0.0);
        device.pointer.frame();
        self.wire.flush()
    }

    pub fn button(&self, button: MouseButton, down: bool) -> Result<()> {
        let code = match button { MouseButton::Left => 0x110, MouseButton::Right => 0x111, MouseButton::Middle => 0x112 };
        self.there(down, |p| {
            p.button(now(), code, if down { ButtonState::Pressed } else { ButtonState::Released });
            p.frame();
        })
    }

    pub fn scroll(&self, dx: i32, dy: i32) -> Result<()> {
        self.there(true, |p| for (n, axis) in [(dy, Axis::VerticalScroll), (dx, Axis::HorizontalScroll)] {
            for _ in 0..n.abs().min(60) {
                p.axis_source(AxisSource::Wheel);
                // One click of a wheel is worth fifteen degrees.
                p.axis_discrete(now(), axis, 15.0 * n.signum() as f64, n.signum());
                p.frame();
            }
        })
    }
}

impl Drop for Mouse { fn drop(&mut self) { lock(&self.device).pointer.destroy(); let _ = self.wire.flush(); } }
