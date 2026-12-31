//! A keyboard of our own, with a layout of our own. The desktop hands its layout to the programs, as it does with that of every other keyboard, and leaves the
//! one of the user alone.
//!
//! The characters lie on the keys that carry letters on every keyboard, in four layers. Some programs look at the number of a key as well and would take
//! one from another place for something else. Four layers and numbers up to 255 are also all that programs for X11 know.
//!
//! What was once on a key stays there, because a program may still have to read what was typed before.

use std::{collections::HashMap, fmt::Write as _, fs::File, io::Write as _, os::fd::AsFd, sync::{Arc, Mutex}, time::{Duration, Instant}};

use anyhow::{Context, Result};
use rustix::fs::{MemfdFlags, memfd_create};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

use super::{super::lock, pointer::now, wire::Wire};
use crate::keys::Key;

/// The keys that carry characters, by their numbers in Linux: the row of digits, then the three rows below it from the left to the right.
const KEYS: [u8; 48] = [
    41, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 43,
    30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 86, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53,
];

/// Two characters for each key, the second one with Shift. A space stands for a free place.
const LAYERS: [&str; 4] = [
    "`~1!2@3#4$5%6^7&8*9(0)-_=+qQwWeErRtTyYuUiIoOpP[{]}\\|aAsSdDfFgGhHjJkKlL;:'\"  zZxXcCvVbBnNmM,<.>/?",
    // The usual Arabic keyboard, with the letters of Persian and Urdu where that one has the same signs as the first layer.
    "\u{630}\u{651}١پ٢چ٣ژ٤گ٥ک٦ی٧ٹ٨ڈ٩ڑ٠ں\u{640}ے٪ہض\u{64e}ص\u{64b}ث\u{64f}ق\u{64c}ف\u{670}غإع‘ه÷خ×ح؛ج٫د٬ٱ\u{66d}\
     ش\u{650}س\u{64d}ي\u{653}ب\u{654}ل\u{655}اأت\u{656}ن،مھكۃط\u{61c}ۀۂئ\u{200f}ء\u{652}ؤ\u{200e}ر\u{200c}آۓى\u{200d}ة’و۔زۆظ؟",
    "´¨¹¡²½³¼¤¾€‰£¥¢§°¶‹›«»–—±¿äÄåÅéÉ®™þÞüÜúÚíÍóÓöÖ“”„‚¬¦áÁßẞðÐêÊèÈëËœŒøØæÆçÇ•…≤≥àÀâÂãÃñÑµ·ìÌîÎïÏôÔõÕ",
    "",
];

const SHIFT: u32 = 1;
const LOCK: u32 = 2;
const CONTROL: u32 = 4;
const ALT: u32 = 8;
const SUPER: u32 = 64;
const LEVEL3: u32 = 128;

/// The other keys: number, name of what they send.
const OTHERS: &[(u8, &str)] = &[
    (1, "Escape"), (14, "BackSpace"), (15, "Tab"), (28, "Return"), (29, "Control_L"), (42, "Shift_L"), (56, "Alt_L"), (57, "space"), (58, "Caps_Lock"),
    (59, "F1"), (60, "F2"), (61, "F3"), (62, "F4"), (63, "F5"), (64, "F6"), (65, "F7"), (66, "F8"), (67, "F9"), (68, "F10"), (87, "F11"), (88, "F12"),
    (99, "Print"), (100, "ISO_Level3_Shift"), (102, "Home"), (103, "Up"), (104, "Prior"), (105, "Left"), (106, "Right"), (107, "End"), (108, "Down"),
    (109, "Next"), (110, "Insert"), (111, "Delete"), (113, "XF86AudioMute"), (114, "XF86AudioLowerVolume"), (115, "XF86AudioRaiseVolume"), (125, "Super_L"),
    (127, "Menu"), (163, "XF86AudioNext"), (164, "XF86AudioPlay"), (165, "XF86AudioPrev"),
    (183, "F13"), (184, "F14"), (185, "F15"), (186, "F16"), (187, "F17"), (188, "F18"), (189, "F19"), (190, "F20"), (191, "F21"), (192, "F22"), (193, "F23"), (194, "F24"),
];

/// A program that has just started, or a window that has just come to the front, needs a moment until it hears its keyboard.
const SETTLE: Duration = Duration::from_millis(60);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place { key: u8, layer: u8, shift: bool }

struct Layout { places: HashMap<char, Place>, free: Vec<Place>, next: usize }

impl Layout {
    fn new() -> Self {
        let (mut places, mut free) = (HashMap::new(), Vec::new());
        // The last layer is filled first, and its places are the first ones to be used again.
        for layer in (0..4u8).rev() {
            let signs: Vec<char> = LAYERS[layer as usize].chars().collect();
            for i in 0..KEYS.len() * 2 {
                let place = Place { key: KEYS[i / 2], layer, shift: i % 2 == 1 };
                match signs.get(i) { Some(c) if *c != ' ' => { places.insert(*c, place); } _ if layer > 0 => free.push(place), _ => {} }
            }
        }
        free.reverse();
        Self { places, free, next: 0 }
    }

    /// Finds a place for every character. Says whether the layout is a new one now, and whether an old character had to go for it.
    fn provide(&mut self, text: impl Iterator<Item = char>) -> (bool, bool) {
        let (mut new, mut lost) = (false, false);
        for c in text {
            if self.places.contains_key(&c) || special(c) || c.is_control() { continue; }
            let place = self.free.pop().unwrap_or_else(|| {
                lost = true;
                let last = Place { key: KEYS[self.next / 2 % KEYS.len()], layer: 3, shift: self.next % 2 == 1 };
                self.next += 1;
                self.places.retain(|_, p| *p != last);
                last
            });
            self.places.insert(c, place);
            new = true;
        }
        (new, lost)
    }

    /// The layout in the language that every program understands. It is written out in full, so that nobody has to have files that belong to it.
    fn text(&self) -> String {
        let at: HashMap<(u8, u8, bool), char> = self.places.iter().map(|(c, p)| ((p.key, p.layer, p.shift), *c)).collect();
        let mut t = String::from("xkb_keymap {\nxkb_keycodes \"orion\" {\nminimum = 8;\nmaximum = 255;\n");
        for key in KEYS.iter().chain(OTHERS.iter().map(|(k, _)| k)) { let _ = writeln!(t, "<I{key}> = {};", *key as u32 + 8); }
        t.push_str(TYPES);
        for key in KEYS {
            // Only the letters of the first layer listen to Caps Lock. A text is typed as it is.
            let letter = at.get(&(key, 0, false)).is_some_and(|c| c.is_ascii_lowercase());
            let _ = write!(t, "key <I{key}> {{ type= \"TWO_LEVEL\", type[group1]= \"{}\"", if letter { "ALPHABETIC" } else { "TWO_LEVEL" });
            for layer in 0..4 {
                let [plain, shifted] = [false, true].map(|s| at.get(&(key, layer, s)).map_or("NoSymbol".into(), |c| format!("U{:04X}", *c as u32)));
                let _ = write!(t, ", symbols[group{}]= [ {plain}, {shifted} ]", layer + 1);
            }
            t.push_str(" };\n");
        }
        for (key, name) in OTHERS { let _ = writeln!(t, "key <I{key}> {{ [ {name} ] }};"); }
        for (name, key) in [("Shift", 42), ("Lock", 58), ("Control", 29), ("Mod1", 56), ("Mod4", 125), ("Mod5", 100)] { let _ = writeln!(t, "modifier_map {name} {{ <I{key}> }};"); }
        t.push_str("};\n};\n");
        t
    }
}

/// The light for Caps Lock looks superfluous, but the X server that serves older programs breaks down when a program asks for the lights and there are none.
const TYPES: &str = r#"indicator 1 = "Caps Lock";
};
xkb_types "orion" {
virtual_modifiers NumLock,Alt,LevelThree,Super;
type "ONE_LEVEL" { modifiers= none; level_name[Level1]= "Any"; };
type "TWO_LEVEL" { modifiers= Shift; map[Shift]= Level2; level_name[Level1]= "Base"; level_name[Level2]= "Shift"; };
type "ALPHABETIC" { modifiers= Shift+Lock; map[Shift]= Level2; map[Lock]= Level2; level_name[Level1]= "Base"; level_name[Level2]= "Caps"; };
type "KEYPAD" { modifiers= Shift+NumLock; map[Shift]= Level2; map[NumLock]= Level2; level_name[Level1]= "Base"; level_name[Level2]= "Number"; };
};
xkb_compatibility "orion" {
virtual_modifiers NumLock,Alt,LevelThree,Super;
interpret.useModMapMods= AnyLevel;
interpret.repeat= False;
interpret ISO_Level3_Shift+AnyOf(all) { virtualModifier= LevelThree; useModMapMods=level1; action= SetMods(modifiers=LevelThree,clearLocks); };
interpret Alt_L+AnyOf(all) { virtualModifier= Alt; action= SetMods(modifiers=modMapMods,clearLocks); };
interpret Super_L+AnyOf(all) { virtualModifier= Super; action= SetMods(modifiers=modMapMods,clearLocks); };
interpret Caps_Lock+AnyOfOrNone(all) { action= LockMods(modifiers=Lock); };
interpret Any+AnyOf(all) { action= SetMods(modifiers=modMapMods,clearLocks); };
indicator "Caps Lock" { whichModState= Locked; modifiers= Lock; };
};
xkb_symbols "orion" {
"#;

/// Characters that have a key of their own on every keyboard.
fn special(c: char) -> bool { matches!(c, '\n' | '\t' | ' ') }

fn other(key: Key) -> Option<(u8, u32)> {
    Some(match key {
        Key::Shift => (42, SHIFT), Key::Ctrl => (29, CONTROL), Key::Alt => (56, ALT), Key::AltGr => (100, LEVEL3), Key::Super => (125, SUPER), Key::CapsLock => (58, 0),
        Key::Enter | Key::Char('\n') => (28, 0), Key::Tab | Key::Char('\t') => (15, 0), Key::Space | Key::Char(' ') => (57, 0),
        Key::Escape => (1, 0), Key::Backspace => (14, 0), Key::Delete => (111, 0), Key::Insert => (110, 0), Key::Menu => (127, 0), Key::PrintScreen => (99, 0),
        Key::Up => (103, 0), Key::Down => (108, 0), Key::Left => (105, 0), Key::Right => (106, 0),
        Key::Home => (102, 0), Key::End => (107, 0), Key::PageUp => (104, 0), Key::PageDown => (109, 0),
        Key::F(n @ 1..=10) => (58 + n, 0), Key::F(n @ 11..=12) => (76 + n, 0), Key::F(n @ 13..=24) => (170 + n, 0),
        Key::VolumeUp => (115, 0), Key::VolumeDown => (114, 0), Key::Mute => (113, 0),
        Key::PlayPause => (164, 0), Key::NextTrack => (163, 0), Key::PreviousTrack => (165, 0),
        Key::Char(_) | Key::F(_) => return None,
    })
}

pub struct Keyboard { wire: Arc<Wire>, device: ZwpVirtualKeyboardV1, board: Mutex<Board>, since: Instant }

struct Board {
    layout: Layout,
    /// The keys that somebody holds down, as programs count them.
    held: u32,
    locked: u32,
    /// What the desktop knows of all this: held, locked, layer.
    told: (u32, u32, u32),
}

impl Keyboard {
    pub fn new(wire: Arc<Wire>) -> Result<Self> {
        let device = wire.tools.keyboards.create_virtual_keyboard(&wire.tools.seat, &wire.qh, ());
        let k = Self { wire, device, board: Mutex::new(Board { layout: Layout::new(), held: 0, locked: 0, told: (0, 0, 0) }), since: Instant::now() };
        k.hand_out(&lock(&k.board).layout)?;
        k.wire.settle().context("the desktop refuses our keyboard")?;
        Ok(k)
    }

    fn hand_out(&self, layout: &Layout) -> Result<()> {
        let mut text = layout.text().into_bytes();
        text.push(0);
        let mut file = File::from(memfd_create("orion-dive layout", MemfdFlags::CLOEXEC)?);
        file.write_all(&text)?;
        // 1 stands for this language.
        self.device.keymap(1, file.as_fd(), text.len() as u32);
        Ok(())
    }

    fn provide(&self, board: &mut Board, text: impl Iterator<Item = char>) -> Result<()> {
        let (new, lost) = board.layout.provide(text);
        // Whoever has not read the last letters yet would read something else from now on.
        if lost { std::thread::sleep(Duration::from_millis(150)); }
        if new {
            self.hand_out(&board.layout)?;
            // With a new layout every program begins again with the first layer and without Shift.
            board.told = (u32::MAX, 0, 0);
        }
        Ok(())
    }

    /// Tells which keys are held and which layer counts. The keys alone do not say that.
    fn tell(&self, board: &mut Board, held: u32, locked: u32, layer: u8) {
        let now = (held, locked, layer as u32);
        if board.told != now { self.device.modifiers(held, 0, locked, layer as u32); board.told = now; }
    }

    fn press(&self, key: u8, down: bool) { self.device.key(now(), key as u32, down as u32); }

    /// Programs that see a keyboard for the first time, and windows that have only just come to the front, would miss the first letters.
    fn settle(&self) {
        let last = self.wire.state().tops.changed.map_or(self.since, |t| t.max(self.since));
        if let Some(left) = SETTLE.checked_sub(last.elapsed()) { std::thread::sleep(left); }
    }

    pub fn key(&self, key: Key, down: bool) -> Result<()> {
        self.settle();
        let mut board = lock(&self.board);
        // In a chord Shift is pressed on its own, so letters use their plain key.
        let key = match key { Key::Char(c) if c.is_alphabetic() => Key::Char(c.to_lowercase().next().unwrap_or(c)), k => k };
        if let Some((code, modifier)) = other(key) {
            self.press(code, down);
            if down { board.held |= modifier } else { board.held &= !modifier }
            if key == Key::CapsLock && down { board.locked ^= LOCK; }
            let (held, locked) = (board.held, board.locked);
            self.tell(&mut board, held, locked, 0);
        } else if let Key::Char(c) = key {
            self.provide(&mut board, [c].into_iter())?;
            let p = *board.layout.places.get(&c).context("this character has no key")?;
            let (held, locked) = (board.held, board.locked);
            self.tell(&mut board, held | if p.shift { SHIFT } else { 0 }, locked, p.layer);
            self.press(p.key, down);
            if !down { self.tell(&mut board, held, locked, 0); }
        }
        self.wire.flush()
    }

    pub fn type_text(&self, text: &str) -> Result<()> {
        self.settle();
        let mut board = lock(&self.board);
        let text: Vec<char> = text.chars().filter(|c| !c.is_control() || special(*c)).collect();
        // A part never needs more new characters than there are places for them.
        for part in text.chunks(32) {
            self.provide(&mut board, part.iter().copied())?;
            for c in part {
                // The space and the like are the same in every layer.
                let layer = board.told.2 as u8;
                let p = other(Key::Char(*c)).map(|(key, _)| Place { key, layer, shift: false }).or_else(|| board.layout.places.get(c).copied()).context("this character has no key")?;
                self.tell(&mut board, if p.shift { SHIFT } else { 0 }, 0, p.layer);
                self.press(p.key, true);
                self.press(p.key, false);
            }
            self.wire.flush()?;
            // A desktop throws a program out that lets too much lie unread, so it gets the time to read.
            self.wire.settle()?;
            std::thread::sleep(Duration::from_millis(part.len() as u64));
        }
        let (held, locked) = (board.held, board.locked);
        self.tell(&mut board, held, locked, 0);
        self.wire.flush()
    }
}

impl Drop for Keyboard { fn drop(&mut self) { self.device.destroy(); let _ = self.wire.flush(); } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_holds_one_character() {
        for (i, layer) in LAYERS.iter().enumerate() { let n = layer.chars().count(); assert!(n == 96 || i == 3 && n == 0, "layer {i} has {n}"); }
        let l = Layout::new();
        let signs = LAYERS.iter().flat_map(|l| l.chars()).filter(|c| *c != ' ').count();
        assert_eq!(l.places.len(), signs, "a character stands there twice");
        assert_eq!(l.places.len() + l.free.len(), 4 * 96 - 2);
    }

    #[test]
    fn everyday_texts_need_no_new_layout() {
        let mut l = Layout::new();
        let all: String = (' '..='~').collect();
        for text in [&all, "مرحباً يا سامي، كيف حالك؟ الموعد يوم ١٥ الساعة ٩٫٣٠", "Grüße aus Köln, très bien, ¿qué tal? São Paulo", "„So“ – 25 € … ‘x’"] {
            assert_eq!(l.provide(text.chars()), (false, false), "{text}");
        }
    }

    #[test]
    fn new_characters_take_free_places_and_old_ones_stay() {
        let mut l = Layout::new();
        assert_eq!(l.provide("a🚀b".chars()), (true, false));
        let rocket = l.places[&'🚀'];
        assert_eq!(rocket.layer, 3);
        // As many as there are places, and all of them typed at once.
        let many: Vec<char> = ('\u{4e00}'..).take(90).collect();
        assert_eq!(l.provide(many.iter().copied()), (true, false));
        assert_eq!(l.places[&'🚀'], rocket);
        let (new, lost) = l.provide(('\u{5000}'..).take(40));
        assert!(new && lost);
        assert!(('\u{5000}'..).take(40).all(|c| l.places.contains_key(&c)) && l.places[&'a'] == Place { key: 30, layer: 0, shift: false });
        assert_eq!(l.places.values().map(|p| (p.key, p.layer, p.shift)).collect::<std::collections::HashSet<_>>().len(), l.places.len());
    }

    #[test]
    fn every_key_that_is_named_is_in_the_layout() {
        let names = [Key::Enter, Key::Tab, Key::Escape, Key::Backspace, Key::Delete, Key::Insert, Key::Space, Key::Up, Key::Down, Key::Left, Key::Right, Key::Home, Key::End,
            Key::PageUp, Key::PageDown, Key::Shift, Key::Ctrl, Key::Alt, Key::AltGr, Key::Super, Key::Menu, Key::CapsLock, Key::PrintScreen, Key::VolumeUp, Key::VolumeDown,
            Key::Mute, Key::PlayPause, Key::NextTrack, Key::PreviousTrack];
        for key in names.into_iter().chain((1..=24).map(Key::F)) {
            let (code, _) = other(key).unwrap();
            let name = OTHERS.iter().find(|(k, _)| *k == code).unwrap().1;
            if let Key::F(n) = key { assert_eq!(name, format!("F{n}")); }
        }
    }
}
