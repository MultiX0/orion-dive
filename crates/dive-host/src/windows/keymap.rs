//! Keys as Windows counts them: the virtual key, the scan code of the first set, and whether the code has the E0 prefix.

use crate::keys::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke { pub vk: u16, pub scan: u16, pub extended: bool }

/// Keys that are the same on every layout.
pub fn fixed(key: Key) -> Option<Stroke> {
    let (vk, scan, extended) = match key {
        Key::Enter => (0x0d, 0x1c, false), Key::Tab => (0x09, 0x0f, false), Key::Escape => (0x1b, 0x01, false),
        Key::Backspace => (0x08, 0x0e, false), Key::Delete => (0x2e, 0x53, true), Key::Insert => (0x2d, 0x52, true), Key::Space => (0x20, 0x39, false),
        Key::Up => (0x26, 0x48, true), Key::Down => (0x28, 0x50, true), Key::Left => (0x25, 0x4b, true), Key::Right => (0x27, 0x4d, true),
        Key::Home => (0x24, 0x47, true), Key::End => (0x23, 0x4f, true), Key::PageUp => (0x21, 0x49, true), Key::PageDown => (0x22, 0x51, true),
        Key::Shift => (0xa0, 0x2a, false), Key::Ctrl => (0xa2, 0x1d, false), Key::Alt => (0xa4, 0x38, false), Key::AltGr => (0xa5, 0x38, true),
        Key::Super => (0x5b, 0x5b, true), Key::Menu => (0x5d, 0x5d, true), Key::CapsLock => (0x14, 0x3a, false), Key::PrintScreen => (0x2c, 0x37, true),
        Key::F(n @ 1..=10) => (0x6f + n as u16, 0x3a + n as u16, false),
        Key::F(n @ 11..=12) => (0x6f + n as u16, 0x4c + n as u16, false),
        Key::F(n @ 13..=23) => (0x6f + n as u16, 0x57 + n as u16, false),
        Key::F(24) => (0x87, 0x76, false),
        Key::VolumeUp => (0xaf, 0x30, true), Key::VolumeDown => (0xae, 0x2e, true), Key::Mute => (0xad, 0x20, true),
        Key::PlayPause => (0xb3, 0x22, true), Key::NextTrack => (0xb0, 0x19, true), Key::PreviousTrack => (0xb1, 0x10, true),
        Key::Char(_) | Key::F(_) => return None,
    };
    Some(Stroke { vk, scan, extended })
}

/// Letters and digits keep their virtual key on every layout, only the place on the keyboard differs.
pub fn plain(c: char) -> Option<u16> {
    match c { 'a'..='z' | 'A'..='Z' | '0'..='9' => Some(c.to_ascii_uppercase() as u16), ' ' => Some(0x20), _ => None }
}

/// Signs on an American keyboard and whether they need Shift, for layouts that do not have them.
pub fn american(c: char) -> Option<(u16, bool)> {
    const SIGNS: [(u16, char, char); 11] = [
        (0xba, ';', ':'), (0xbb, '=', '+'), (0xbc, ',', '<'), (0xbd, '-', '_'), (0xbe, '.', '>'), (0xbf, '/', '?'),
        (0xc0, '`', '~'), (0xdb, '[', '{'), (0xdc, '\\', '|'), (0xdd, ']', '}'), (0xde, '\'', '"'),
    ];
    if let Some(i) = ")!@#$%^&*(".find(c) { return Some((0x30 + i as u16, true)); }
    SIGNS.iter().find(|s| s.1 == c || s.2 == c).map(|s| (s.0, s.2 == c))
}

pub fn is_modifier(key: Key) -> bool { matches!(key, Key::Shift | Key::Ctrl | Key::Alt | Key::AltGr | Key::Super) }

/// The character that a chord writes when it holds nothing but a character and perhaps Shift.
pub fn written(chord: &[Key]) -> Option<char> {
    match chord {
        [Key::Char(c)] => Some(*c),
        [Key::Shift, Key::Char(c)] if c.is_alphabetic() => c.to_uppercase().next(),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reserved { Lock, Attention }

/// Chords that Windows accepts only from a real keyboard.
pub fn reserved(down: &[Key]) -> Option<Reserved> {
    let has = |k: Key| down.contains(&k);
    if down.len() == 2 && has(Key::Super) && (has(Key::Char('l')) || has(Key::Char('L'))) { return Some(Reserved::Lock); }
    (has(Key::Ctrl) && (has(Key::Alt) || has(Key::AltGr)) && has(Key::Delete)).then_some(Reserved::Attention)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::parse;

    #[test]
    fn every_named_key_has_one_stroke() {
        let names = ["enter", "tab", "escape", "backspace", "delete", "insert", "space", "up", "down", "left", "right", "home", "end", "pageup", "pagedown",
            "shift", "ctrl", "alt", "altgr", "super", "menu", "capslock", "printscreen", "volumeup", "volumedown", "mute", "playpause", "nexttrack", "previoustrack"];
        let mut all: Vec<Stroke> = names.iter().map(|n| fixed(parse(n).unwrap()[0]).unwrap_or_else(|| panic!("{n} has no stroke"))).collect();
        all.extend((1..=24).map(|n| fixed(Key::F(n)).unwrap()));
        for (i, a) in all.iter().enumerate() {
            assert!(a.vk != 0 && a.scan != 0 && a.scan < 0x80, "{a:?}");
            assert!(all[i + 1..].iter().all(|b| b.vk != a.vk && (b.scan, b.extended) != (a.scan, a.extended)), "{a:?} is there twice");
        }
        assert_eq!(fixed(Key::Char('a')), None);
        assert_eq!(fixed(Key::F(0)), None);
        assert_eq!(fixed(Key::F(25)), None);
    }

    #[test]
    fn function_keys() {
        let codes = |n| fixed(Key::F(n)).map(|s| (s.vk, s.scan)).unwrap();
        assert_eq!((codes(1), codes(10), codes(11), codes(12)), ((0x70, 0x3b), (0x79, 0x44), (0x7a, 0x57), (0x7b, 0x58)));
        assert_eq!((codes(13), codes(23), codes(24)), ((0x7c, 0x64), (0x86, 0x6e), (0x87, 0x76)));
    }

    #[test]
    fn arrows_are_extended_and_the_number_pad_is_not_meant() {
        for k in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::Insert, Key::Delete, Key::AltGr, Key::Super] {
            assert!(fixed(k).unwrap().extended, "{k:?}");
        }
        assert!(!fixed(Key::Ctrl).unwrap().extended && !fixed(Key::Enter).unwrap().extended);
    }

    #[test]
    fn letters_and_signs() {
        assert_eq!((plain('c'), plain('C'), plain('7'), plain('/'), plain('ä')), (Some(0x43), Some(0x43), Some(0x37), None, None));
        assert_eq!((american('/'), american('?'), american('+'), american('!'), american(')')), (Some((0xbf, false)), Some((0xbf, true)), Some((0xbb, true)), Some((0x31, true)), Some((0x30, true))));
        assert_eq!(american('é'), None);
    }

    #[test]
    fn what_a_chord_writes() {
        assert_eq!(written(&[Key::Char('T')]), Some('T'));
        assert_eq!(written(&[Key::Shift, Key::Char('t')]), Some('T'));
        assert_eq!(written(&[Key::Ctrl, Key::Char('t')]), None);
        assert_eq!(written(&[Key::Shift, Key::Char('1')]), None);
    }

    #[test]
    fn chords_that_windows_keeps_for_itself() {
        assert_eq!(reserved(&parse("super+l").unwrap()), Some(Reserved::Lock));
        assert_eq!(reserved(&parse("ctrl+alt+delete").unwrap()), Some(Reserved::Attention));
        assert_eq!(reserved(&parse("ctrl+l").unwrap()), None);
        assert_eq!(reserved(&parse("ctrl+super+l").unwrap()), None);
        assert_eq!(reserved(&parse("ctrl+shift+delete").unwrap()), None);
    }
}
