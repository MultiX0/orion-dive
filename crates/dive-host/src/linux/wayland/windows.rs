//! The open windows, as the desktop tells them to its own panels.

use std::time::Instant;

use anyhow::{Context, Result};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

use super::wire::{State, Wire};
use crate::Window;

#[derive(Default)]
pub struct Tops {
    list: Vec<Top>,
    count: u64,
    /// When another window came to the front.
    pub changed: Option<Instant>,
}

pub struct Top {
    pub id: u64,
    handle: ZwlrForeignToplevelHandleV1,
    pub title: String,
    pub app: String,
    front: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    minimized: bool,
    /// Grows with every window that comes to the front, so the largest is the uppermost.
    stamp: u64,
}

impl Tops {
    pub fn front(&self) -> Option<&Top> { self.list.iter().find(|t| t.front) }

    fn find(&mut self, handle: &ZwlrForeignToplevelHandleV1) -> Option<&mut Top> { self.list.iter_mut().find(|t| t.handle.id() == handle.id()) }

    /// The uppermost first. The protocol says nothing about places.
    pub fn list(&self) -> Vec<Window> {
        let mut all: Vec<&Top> = self.list.iter().collect();
        all.sort_by_key(|t| (!t.front, t.minimized, std::cmp::Reverse(t.stamp)));
        all.into_iter().map(|t| Window { id: t.id, title: t.title.clone(), app: t.app.clone(), front: t.front, rect: Default::default() }).collect()
    }
}

pub fn handle(wire: &Wire, id: u64) -> Result<ZwlrForeignToplevelHandleV1> {
    wire.state().tops.list.iter().find(|t| t.id == id).map(|t| t.handle.clone()).context("this window is not there any more")
}

pub fn focus(wire: &Wire, id: u64) -> Result<()> {
    let handle = handle(wire, id)?;
    handle.unset_minimized();
    handle.activate(&wire.tools.seat);
    wire.settle()
}

pub fn close(wire: &Wire, id: u64) -> Result<()> {
    handle(wire, id)?.close();
    wire.settle()
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(state: &mut Self, _: &ZwlrForeignToplevelManagerV1, event: zwlr_foreign_toplevel_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel: handle } = event {
            state.tops.count += 1;
            let (id, title, app) = (state.tops.count, String::new(), String::new());
            state.tops.list.push(Top { id, handle, title, app, front: false, maximized: false, fullscreen: false, minimized: false, stamp: 0 });
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ())]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(state: &mut Self, handle: &ZwlrForeignToplevelHandleV1, event: zwlr_foreign_toplevel_handle_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use zwlr_foreign_toplevel_handle_v1::Event;
        let count = state.tops.count + 1;
        let Some(top) = state.tops.find(handle) else { return };
        match event {
            Event::Title { title } => top.title = title,
            Event::AppId { app_id } => top.app = app_id,
            Event::State { state: words } => {
                let has = |n: u32| words.chunks_exact(4).any(|w| w == n.to_ne_bytes());
                let front = has(2);
                (top.maximized, top.minimized, top.fullscreen) = (has(0), has(1), has(3));
                if std::mem::replace(&mut top.front, front) != front && front {
                    top.stamp = count;
                    state.tops.count = count;
                    state.tops.changed = Some(Instant::now());
                }
            }
            Event::Closed => { handle.destroy(); state.tops.list.retain(|t| t.handle.id() != handle.id()); }
            _ => {}
        }
    }
}
