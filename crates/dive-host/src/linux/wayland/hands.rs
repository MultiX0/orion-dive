//! Notices people at the computer when the real devices cannot be read. All that a desktop tells then is that somebody is active, not who and not how.

use std::{sync::Arc, time::{Duration, Instant}};

use anyhow::{Context, Result};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{ext_idle_notification_v1::{Event, ExtIdleNotificationV1}, ext_idle_notifier_v1::ExtIdleNotifierV1};

use super::wire::{Listener, State, Wire};
use crate::Touch;

/// Somebody who listens needs to know that hands are there, not how often. A fast mouse reports a thousand times a second.
const REST: Duration = Duration::from_millis(100);
/// Two signs within this time are a hand. A single one can come from a table that somebody has knocked against.
const CLOSE: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Idle {
    watch: Option<ExtIdleNotificationV1>,
    wanted: bool,
    /// Our own input that is on its way, and the sign after which the last of it is done.
    under_way: u32,
    last: u64,
    reached: u64,
    before: Option<Instant>,
    touched: bool,
    rest: Option<Instant>,
}

impl Idle {
    pub fn reached(&mut self, mark: u64) { self.reached = self.reached.max(mark); }

    /// Whether a program that keeps the screen lit would also keep this from hearing anything.
    pub fn deafened(&self, notifier: Option<&ExtIdleNotifierV1>) -> bool { self.wanted && notifier.is_some_and(|n| n.version() < 2) }

    pub fn take(&mut self) -> bool { std::mem::take(&mut self.touched) }

    /// How long the desktop can still be left alone.
    pub fn rest(&self) -> Option<Duration> { self.rest.map(|t| t.saturating_duration_since(Instant::now())) }

    fn sign(&mut self) {
        // The desktop handles things in their order. What it says before the sign that ends our own input can only be about that.
        if self.under_way > 0 || self.reached < self.last { return; }
        let now = Instant::now();
        if self.before.replace(now).is_none_or(|t| now - t > CLOSE) { return; }
        (self.touched, self.rest) = (true, Some(now + REST));
        if let Some(w) = self.watch.take() { w.destroy(); }
    }
}

impl State {
    /// Listens again after a rest.
    pub fn go_on(&mut self, qh: &QueueHandle<Self>) {
        if !self.idle.wanted || self.idle.watch.is_some() || self.idle.rest().is_some_and(|t| !t.is_zero()) { return; }
        let Some(notifier) = &self.tools.idle else { return };
        // Without a time to wait it tells every single sign of life. The newer kind also does it while a film is running.
        let (seat, newer) = (&self.tools.seat, notifier.version() >= 2);
        self.idle.watch = Some(if newer { notifier.get_input_idle_notification(0, seat, qh, ()) } else { notifier.get_idle_notification(0, seat, qh, ()) });
        self.idle.rest = None;
    }
}

pub fn start(wire: &Wire, f: Listener) -> Result<()> {
    wire.tools.idle.as_ref().context("this desktop does not tell when somebody uses the computer, and this account may not read the devices")?;
    wire.listen(f);
    let mut state = wire.state();
    state.idle.wanted = true;
    state.go_on(&wire.qh);
    drop(state);
    wire.settle()
}

impl Wire {
    /// Sends input of our own. It does not count as somebody's hands.
    pub fn act(&self, input: impl FnOnce() -> Result<()>) -> Result<()> {
        let watched = { let mut s = self.state(); if s.idle.wanted { s.idle.under_way += 1; } s.idle.wanted };
        let done = input();
        if !watched { return done.and_then(|_| self.flush()); }
        let mark = self.mark();
        let mut state = self.state();
        state.idle.under_way -= 1;
        if let Ok(mark) = mark { state.idle.last = state.idle.last.max(mark); }
        done.and(mark.map(|_| ()))
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn event(state: &mut Self, _: &ExtIdleNotificationV1, event: Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let Event::Resumed = event { state.idle.sign(); }
    }
}

/// Reports through `f`, unless this is the news that the desktop has ended.
pub fn only_the_end(f: Listener) -> Listener { Arc::new(move |t| if t == Touch::Gone { f(t) }) }
