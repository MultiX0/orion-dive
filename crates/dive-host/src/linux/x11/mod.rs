//! A desktop on an X server.

pub mod screen;
mod watch;

use std::{collections::HashMap, sync::Mutex, time::Duration};

use anyhow::{Context, Result, bail};
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    protocol::{
        xproto::{self, Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, Keycode, Window as XWindow},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::{access::{Access, Fit}, media, programs, session::Session};
use crate::{Closed, Controls, Frame, Impossible, Machine, Media, MouseButton, Power, Rect, Sound, Touch, Window, keys::Key};

const SHIFT: u32 = 0xffe1;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_CLIENT_LIST_STACKING, _NET_ACTIVE_WINDOW, _NET_CLOSE_WINDOW, _NET_WM_NAME, _GTK_FRAME_EXTENTS, UTF8_STRING,
    }
}

pub struct X11 {
    x: RustConnection,
    root: XWindow,
    atoms: Atoms,
    keys: Mutex<Keymap>,
    access: Option<Access>,
    frame: Mutex<Vec<XWindow>>,
    screen: screen::Screen,
    session: Session,
}

struct Keymap {
    first: Keycode,
    per: usize,
    syms: Vec<u32>,
    /// Keys without a meaning, borrowed for characters that the layout does not have.
    spare: Vec<Keycode>,
    borrowed: HashMap<u32, Keycode>,
}

impl Keymap {
    fn find(&self, sym: u32) -> Option<(Keycode, bool)> {
        if let Some(code) = self.borrowed.get(&sym) { return Some((*code, false)); }
        for level in 0..2.min(self.per) {
            for (i, row) in self.syms.chunks(self.per).enumerate() {
                if row[level] == sym { return Some((self.first + i as u8, level == 1)); }
            }
        }
        None
    }
}

impl X11 {
    pub fn new() -> Result<Self> {
        let (x, screen) = x11rb::connect(None).context(Impossible::NoScreen)?;
        let root = x.setup().roots[screen].root;
        x.xtest_get_version(2, 2)?.reply().context("the X server has no XTEST extension")?;
        let atoms = Atoms::new(&x)?.reply()?;
        let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
        let map = x.get_keyboard_mapping(first, last - first + 1)?.reply()?;
        let per = map.keysyms_per_keycode as usize;
        let spare = map.keysyms.chunks(per).enumerate().filter(|(_, r)| r.iter().all(|s| *s == 0)).map(|(i, _)| first + i as u8).collect();
        let keys = Mutex::new(Keymap { first, per, syms: map.keysyms, spare, borrowed: HashMap::new() });
        let access = Access::new().inspect_err(|e| eprintln!("controls of programs cannot be read: {e}")).ok();
        Ok(Self { x, root, atoms, keys, access, frame: Mutex::new(Vec::new()), screen: screen::Screen::new(None)?, session: Session::new() })
    }

    /// Input for a locked session would end up in the field for the password.
    fn unlocked(&self) -> Result<()> { if self.session.locked() { bail!(Closed::Locked) } Ok(()) }

    fn send(&self, kind: u8, detail: u8, x: i32, y: i32) -> Result<()> {
        self.x.xtest_fake_input(kind, detail, CURRENT_TIME, self.root, x as i16, y as i16, 0)?.check()?;
        Ok(())
    }

    fn press(&self, code: Keycode, down: bool) -> Result<()> {
        self.send(if down { xproto::KEY_PRESS_EVENT } else { xproto::KEY_RELEASE_EVENT }, code, 0, 0)
    }

    /// Makes sure every symbol has a key, borrowing unused keys when needed.
    fn provide(&self, wanted: &[u32]) -> Result<()> {
        let mut map = self.keys.lock().unwrap();
        let mut missing: Vec<u32> = wanted.iter().copied().filter(|s| map.find(*s).is_none()).collect();
        missing.sort_unstable();
        missing.dedup();
        if missing.is_empty() { return Ok(()); }
        if map.borrowed.len() + missing.len() > map.spare.len() { map.borrowed.clear(); }
        if missing.len() > map.spare.len() { bail!("too many different characters at once"); }
        for sym in missing {
            let code = map.spare[map.borrowed.len()];
            self.x.change_keyboard_mapping(1, code, 2, &[sym, sym])?.check()?;
            map.borrowed.insert(sym, code);
        }
        drop(map);
        self.x.sync()?;
        // Programs read the new layout when they are told about it.
        std::thread::sleep(Duration::from_millis(60));
        Ok(())
    }

    fn tap(&self, sym: u32) -> Result<()> {
        let (code, shifted) = self.keys.lock().unwrap().find(sym).context("this character has no key")?;
        let shift = self.keys.lock().unwrap().find(SHIFT).map(|(c, _)| c);
        if let (true, Some(s)) = (shifted, shift) { self.press(s, true)?; }
        self.press(code, true)?;
        self.press(code, false)?;
        if let (true, Some(s)) = (shifted, shift) { self.press(s, false)?; }
        Ok(())
    }

    fn property(&self, w: XWindow, name: Atom, kind: impl Into<Atom>) -> Result<xproto::GetPropertyReply> {
        Ok(self.x.get_property(false, w, name, kind, 0, 4096)?.reply()?)
    }

    fn front(&self) -> Option<XWindow> {
        self.property(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW).ok()?.value32()?.next().filter(|w| *w != 0)
    }

    fn title(&self, w: XWindow) -> String {
        for (name, kind) in [(self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING), (AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())] {
            if let Ok(p) = self.property(w, name, kind) && !p.value.is_empty() { return String::from_utf8_lossy(&p.value).into_owned(); }
        }
        String::new()
    }

    fn tell_manager(&self, w: XWindow, what: Atom) -> Result<()> {
        let event = ClientMessageEvent::new(32, w, what, [2, CURRENT_TIME, 0, 0, 0]);
        self.x.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event)?.check()?;
        Ok(())
    }

    fn place(&self, w: XWindow) -> Option<Rect> {
        let g = self.x.get_geometry(w).ok()?.reply().ok()?;
        let p = self.x.translate_coordinates(w, self.root, 0, 0).ok()?.reply().ok()?;
        // Programs that draw their own shadow count it as a part of the window, and say here how wide it is on the left, the right, above and below.
        let shadow = self.property(w, self.atoms._GTK_FRAME_EXTENTS, AtomEnum::CARDINAL).ok().and_then(|p| <[u32; 4]>::try_from(p.value32()?.collect::<Vec<_>>()).ok());
        let [left, right, above, below] = shadow.unwrap_or_default().map(|n| n as i32);
        Some(Rect { x: p.dst_x as i32 + left, y: p.dst_y as i32 + above, w: g.width as i32 - left - right, h: g.height as i32 - above - below })
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        for code in self.keys.lock().unwrap().borrowed.values() {
            let _ = self.x.change_keyboard_mapping(1, *code, 2, &[0, 0]);
        }
        let _ = self.x.sync();
    }
}

impl Machine for X11 {
    fn size(&self) -> (u32, u32) {
        self.x.get_geometry(self.root).ok().and_then(|c| c.reply().ok()).map_or((1280, 720), |g| (g.width as u32, g.height as u32))
    }

    fn capture(&self) -> Result<Frame> { self.unlocked()?; self.screen.capture() }

    fn changes(&self) -> u64 { self.screen.changes() }

    fn pointer(&self) -> Result<(i32, i32)> {
        let p = self.x.query_pointer(self.root)?.reply()?;
        Ok((p.root_x as i32, p.root_y as i32))
    }

    fn move_to(&self, x: i32, y: i32) -> Result<()> { self.unlocked()?; self.send(xproto::MOTION_NOTIFY_EVENT, 0, x, y) }

    fn button(&self, button: MouseButton, down: bool) -> Result<()> {
        self.unlocked()?;
        let n = match button { MouseButton::Left => 1, MouseButton::Middle => 2, MouseButton::Right => 3 };
        self.send(if down { xproto::BUTTON_PRESS_EVENT } else { xproto::BUTTON_RELEASE_EVENT }, n, 0, 0)
    }

    fn scroll(&self, dx: i32, dy: i32) -> Result<()> {
        self.unlocked()?;
        for (n, up, down) in [(dy, 4, 5), (dx, 6, 7)] {
            for _ in 0..n.abs().min(60) {
                let b = if n < 0 { up } else { down };
                self.send(xproto::BUTTON_PRESS_EVENT, b, 0, 0)?;
                self.send(xproto::BUTTON_RELEASE_EVENT, b, 0, 0)?;
            }
        }
        Ok(())
    }

    fn key(&self, key: Key, down: bool) -> Result<()> {
        self.unlocked()?;
        // In a chord Shift is pressed on its own, so letters use their plain key.
        let sym = match key { Key::Char(c) if c.is_alphabetic() => char_sym(c.to_lowercase().next().unwrap_or(c)), k => key_sym(k) };
        self.provide(&[sym])?;
        let (code, shifted) = self.keys.lock().unwrap().find(sym).context("this key does not exist here")?;
        let shift = self.keys.lock().unwrap().find(SHIFT).map(|(c, _)| c);
        if let (true, true, Some(s)) = (shifted, down, shift) { self.press(s, true)?; }
        self.press(code, down)?;
        if let (true, false, Some(s)) = (shifted, down, shift) { self.press(s, false)?; }
        Ok(())
    }

    fn type_text(&self, text: &str) -> Result<()> {
        self.unlocked()?;
        let syms: Vec<u32> = text.chars().filter(|c| *c != '\r').map(char_sym).collect();
        // A part never needs more different characters than there are unused keys.
        for part in syms.chunks(24) {
            self.provide(part)?;
            for sym in part { self.tap(*sym)?; }
        }
        Ok(())
    }

    fn windows(&self) -> Result<Vec<Window>> {
        let front = self.front();
        let list = self.property(self.root, self.atoms._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW)?;
        let ids: Vec<XWindow> = list.value32().map(|v| v.collect()).unwrap_or_default();
        Ok(ids.into_iter().rev().map(|w| {
            let class = self.property(w, AtomEnum::WM_CLASS.into(), AtomEnum::STRING).map(|p| p.value).unwrap_or_default();
            let app = class.split(|b| *b == 0).filter(|p| !p.is_empty()).next_back().map(|p| String::from_utf8_lossy(p).into_owned()).unwrap_or_default();
            Window { id: w as u64, title: self.title(w), app, front: Some(w) == front, rect: self.place(w).unwrap_or_default() }
        }).collect())
    }

    fn focus(&self, id: u64) -> Result<()> { self.tell_manager(id as XWindow, self.atoms._NET_ACTIVE_WINDOW) }

    fn close(&self, id: u64) -> Result<()> {
        let event = ClientMessageEvent::new(32, id as XWindow, self.atoms._NET_CLOSE_WINDOW, [CURRENT_TIME, 2, 0, 0, 0]);
        self.x.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event)?.check()?;
        Ok(())
    }

    fn controls(&self) -> Result<Controls> {
        let Some(access) = &self.access else { return Ok(Vec::new().into()) };
        self.unlocked()?;
        let (w, h) = self.size();
        let place = self.front().and_then(|w| self.place(w)).unwrap_or_default();
        // Some toolkits count from the corner of their window instead of the screen.
        let fit = |_: &str, own: Rect| {
            let (x, y) = if (own.x, own.y) == (0, 0) { (place.x, place.y) } else { (0, 0) };
            Some(Fit { scale: 1.0, x: x as f64, y: y as f64 })
        };
        Ok(access.front_window(fit, Rect { x: 0, y: 0, w: w as i32, h: h as i32 }))
    }

    fn open(&self, target: &str) -> Result<String> { programs::open(target) }

    fn power(&self, action: Power) -> Result<()> { super::power(action) }
    fn sound(&self) -> Result<Sound> { media::sound() }
    fn set_sound(&self, percent: Option<u8>, muted: Option<bool>) -> Result<Sound> { media::set_sound(percent, muted) }
    fn media(&self, action: Media) -> Result<()> { media::player(action) }
    fn notify(&self, title: &str, text: &str) -> Result<()> { self.session.note(title, text) }
    fn stay_awake(&self, on: bool) -> Result<()> { self.session.stay_awake(on) }

    fn show_frame(&self, on: bool) -> Result<()> {
        let mut frame = self.frame.lock().unwrap();
        for w in frame.drain(..) { let _ = self.x.destroy_window(w); }
        if on {
            const THICK: u16 = 3;
            let (w, h) = self.size();
            let (w, h) = (w as u16, h as u16);
            for (x, y, w, h) in [(0, 0, w, THICK), (0, (h - THICK) as i16, w, THICK), (0, 0, THICK, h), ((w - THICK) as i16, 0, THICK, h)] {
                let id = self.x.generate_id()?;
                let look = xproto::CreateWindowAux::new().override_redirect(1).background_pixel(0x00a8_ccd8);
                self.x.create_window(x11rb::COPY_DEPTH_FROM_PARENT, id, self.root, x, y, w, h, 0, xproto::WindowClass::INPUT_OUTPUT, 0, &look)?;
                // Clicks go through to what lies under the frame.
                x11rb::protocol::shape::ConnectionExt::shape_rectangles(&self.x, x11rb::protocol::shape::SO::SET, x11rb::protocol::shape::SK::INPUT, xproto::ClipOrdering::UNSORTED, id, 0, 0, &[])?;
                self.x.map_window(id)?;
                frame.push(id);
            }
        }
        self.x.flush()?;
        Ok(())
    }

    fn watch_hands(&self, f: Box<dyn Fn(Touch) + Send + Sync>) -> Result<()> { watch::start(f) }
}

fn char_sym(c: char) -> u32 {
    match c {
        '\n' => 0xff0d,
        '\t' => 0xff09,
        ' '..='~' | '\u{a0}'..='\u{ff}' => c as u32,
        _ => 0x0100_0000 | c as u32,
    }
}

fn key_sym(key: Key) -> u32 {
    match key {
        Key::Char(c) => char_sym(c),
        Key::Enter => 0xff0d, Key::Tab => 0xff09, Key::Escape => 0xff1b, Key::Backspace => 0xff08, Key::Delete => 0xffff,
        Key::Insert => 0xff63, Key::Space => 0x20, Key::Up => 0xff52, Key::Down => 0xff54, Key::Left => 0xff51, Key::Right => 0xff53,
        Key::Home => 0xff50, Key::End => 0xff57, Key::PageUp => 0xff55, Key::PageDown => 0xff56,
        Key::Shift => SHIFT, Key::Ctrl => 0xffe3, Key::Alt => 0xffe9, Key::AltGr => 0xfe03, Key::Super => 0xffeb,
        Key::Menu => 0xff67, Key::CapsLock => 0xffe5, Key::PrintScreen => 0xff61, Key::F(n) => 0xffbd + n as u32,
        Key::VolumeUp => 0x1008_ff13, Key::VolumeDown => 0x1008_ff11, Key::Mute => 0x1008_ff12,
        Key::PlayPause => 0x1008_ff14, Key::NextTrack => 0x1008_ff17, Key::PreviousTrack => 0x1008_ff16,
    }
}
