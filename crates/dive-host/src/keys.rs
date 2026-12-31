//! Key names as people and models write them: "Return", "ctrl+shift+t", "Page_Down", "super".

use anyhow::{Result, bail};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Char(char),
    Enter, Tab, Escape, Backspace, Delete, Insert, Space,
    Up, Down, Left, Right, Home, End, PageUp, PageDown,
    Shift, Ctrl, Alt, AltGr, Super, Menu, CapsLock, PrintScreen,
    F(u8),
    VolumeUp, VolumeDown, Mute, PlayPause, NextTrack, PreviousTrack,
}

impl Key {
    /// Keys that do nothing by themselves and change what another one does.
    pub fn is_modifier(self) -> bool { matches!(self, Key::Shift | Key::Ctrl | Key::Alt | Key::AltGr | Key::Super) }
}

/// The keys that are held come first, in whatever order they were written. There is at most one other key.
pub fn parse(chord: &str) -> Result<Vec<Key>> {
    let chord = chord.trim();
    if chord.is_empty() { bail!("no key given"); }
    // "+" alone and "ctrl++" mean the plus key itself.
    let parts: Vec<&str> = match chord {
        "+" => vec!["+"],
        c if c.ends_with("++") => c[..c.len() - 2].split('+').chain(["+"]).collect(),
        c => c.split('+').collect(),
    };
    let all = parts.into_iter().map(|p| one(p.trim())).collect::<Result<Vec<Key>>>()?;
    let (mut keys, other): (Vec<Key>, Vec<Key>) = all.into_iter().partition(|k| k.is_modifier());
    if other.len() > 1 { bail!("\"{chord}\" holds more than one key beside Ctrl, Shift, Alt and Super, press them one after the other"); }
    keys.extend(other);
    Ok(keys)
}

/// A chord as people write it, for example "Ctrl+Shift+T".
pub fn name(chord: &[Key]) -> String {
    let one = |k: &Key| match k {
        Key::Char(c) => c.to_uppercase().to_string(),
        Key::F(n) => format!("F{n}"),
        Key::Escape => "Esc".into(),
        Key::PageUp => "Page Up".into(),
        Key::PageDown => "Page Down".into(),
        k => format!("{k:?}"),
    };
    chord.iter().map(one).collect::<Vec<_>>().join("+")
}

fn one(name: &str) -> Result<Key> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) { return Ok(Key::Char(c)); }
    let n: String = name.chars().filter(|c| !matches!(c, '_' | '-' | ' ')).collect::<String>().to_lowercase();
    if let Some(num) = n.strip_prefix('f').and_then(|d| d.parse::<u8>().ok())
        && (1..=24).contains(&num) { return Ok(Key::F(num)); }
    Ok(match n.as_str() {
        "return" | "enter" | "kpenter" => Key::Enter,
        "tab" => Key::Tab,
        "esc" | "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "del" | "delete" => Key::Delete,
        "ins" | "insert" => Key::Insert,
        "space" => Key::Space,
        "up" | "arrowup" => Key::Up,
        "down" | "arrowdown" => Key::Down,
        "left" | "arrowleft" => Key::Left,
        "right" | "arrowright" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "prior" | "pgup" => Key::PageUp,
        "pagedown" | "next" | "pgdn" => Key::PageDown,
        "shift" | "shiftl" | "shiftr" => Key::Shift,
        "ctrl" | "control" | "controll" | "controlr" => Key::Ctrl,
        "alt" | "option" | "altl" => Key::Alt,
        "altgr" | "altr" | "isolevel3shift" => Key::AltGr,
        "super" | "superl" | "superr" | "win" | "windows" | "meta" | "cmd" | "command" => Key::Super,
        "menu" => Key::Menu,
        "capslock" => Key::CapsLock,
        "print" | "printscreen" | "prtsc" => Key::PrintScreen,
        "volumeup" | "xf86audioraisevolume" => Key::VolumeUp,
        "volumedown" | "xf86audiolowervolume" => Key::VolumeDown,
        "mute" | "volumemute" | "xf86audiomute" => Key::Mute,
        "playpause" | "xf86audioplay" => Key::PlayPause,
        "nexttrack" | "xf86audionext" => Key::NextTrack,
        "previoustrack" | "xf86audioprev" => Key::PreviousTrack,
        "plus" => Key::Char('+'),
        "minus" => Key::Char('-'),
        "comma" => Key::Char(','),
        "period" => Key::Char('.'),
        "slash" => Key::Char('/'),
        "equal" => Key::Char('='),
        _ => bail!("unknown key \"{name}\""),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_people_use() {
        assert_eq!(parse("Return").unwrap(), [Key::Enter]);
        assert_eq!(parse("ctrl+shift+T").unwrap(), [Key::Ctrl, Key::Shift, Key::Char('T')]);
        assert_eq!(parse("Page_Down").unwrap(), [Key::PageDown]);
        assert_eq!(parse("alt+F4").unwrap(), [Key::Alt, Key::F(4)]);
        assert_eq!(parse("f").unwrap(), [Key::Char('f')]);
        assert_eq!(parse("Return+shift").unwrap(), [Key::Shift, Key::Enter]);
        assert_eq!(parse("super").unwrap(), [Key::Super]);
        assert!(parse("a+b").is_err() && parse("ctrl+k+Return").is_err());
    }

    #[test]
    fn a_chord_can_be_read() {
        for (chord, read) in [("ctrl+shift+delete", "Ctrl+Shift+Delete"), ("alt+f4", "Alt+F4"), ("ctrl+w", "Ctrl+W"), ("Return", "Enter"), ("page_down", "Page Down")] { assert_eq!(name(&parse(chord).unwrap()), read); }
    }

    #[test]
    fn plus_is_a_key_too() {
        assert_eq!(parse("+").unwrap(), [Key::Char('+')]);
        assert_eq!(parse("ctrl++").unwrap(), [Key::Ctrl, Key::Char('+')]);
    }

    #[test]
    fn unknown_names_fail() {
        assert!(parse("hyperspace").is_err());
        assert!(parse("").is_err());
        assert!(parse("F40").is_err());
    }
}
