//! Where the keyboard is and what has been typed there, as far as this program knows.

use dive_host::{Control, MouseButton, Window, keys::Key};

use crate::{action::Action, names, rules::is_button};

/// Stands for text that nobody has seen here, such as the clipboard. A command with it is never taken for a harmless one.
pub const UNSEEN: &str = " [unseen text] ";
/// Whether nothing that was seen being typed stands in a line.
pub fn is_blank(typed: &str) -> bool { typed.replace(UNSEEN, "").trim().is_empty() }
const LONGEST: usize = 2000;
/// With these the prompts of the usual shells end.
const SIGNS: [char; 5] = ['$', '#', '%', '>', '\u{276f}'];
/// The list of controls shows this much of a text.
const MOST_SHOWN: usize = 160;
/// So many unfinished lines are remembered.
const MOST_LEFT: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// Since the last Enter.
    pub typed: String,
    /// Name and kind of the control that was used last.
    pub field: String,
    pub role: String,
    /// The state of that control, when it was seen since it was used.
    pub state: String,
    window: Option<u64>,
    place: Kind,
    /// Lines that were begun in terminals and still stand there, by window.
    left: Vec<(u64, String)>,
    /// The line of a terminal that was read from the screen, as long as nothing was typed behind it.
    read: String,
    /// The last line that was sent to a terminal or given up. As long as it runs without a word it stands there as well.
    sent: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind { Terminal, Launcher, #[default] Other }

impl Track {
    /// The window in front, and the control that has the keyboard, when the system says so.
    pub fn look(&mut self, front: Option<&Window>, controls: &[Control]) {
        let kind = match front { Some(w) if names::is_terminal(&w.app) => Kind::Terminal, Some(w) if names::starts_things(&w.app, &w.title, "") => Kind::Launcher, _ => Kind::Other };
        if front.map(|w| w.id) != self.window {
            // A start menu can become another window while somebody types into it.
            let typed = if (self.place, kind) == (Kind::Launcher, Kind::Launcher) { std::mem::take(&mut self.typed) } else { String::new() };
            self.leave();
            self.window = front.map(|w| w.id);
            self.typed = self.left.iter().position(|(id, _)| Some(*id) == self.window).map_or(typed, |i| self.left.remove(i).1);
        }
        self.place = kind;
        let Some(c) = controls.iter().find(|c| c.usable && c.is("focused")) else { return };
        let same = (&c.name, &c.role) == (&self.field, &self.role);
        // What was typed while nobody knew where went into this one.
        let known = !self.field.is_empty() || !self.role.is_empty();
        self.field = c.name.clone();
        self.role = c.role.clone();
        self.state = c.value.clone();
        // A terminal shows more than the line that is being typed, and it calls itself whatever runs in it.
        if kind == Kind::Terminal || c.role == "terminal" { return self.reread(c.text().unwrap_or_default()); }
        if known && !same { self.typed.clear(); }
        // Somebody else may have written into it.
        if let Some(text) = c.text() && !self.continues(text) { self.typed = text.into(); }
    }

    /// What somebody else has begun to type in a terminal is only known from the screen.
    fn reread(&mut self, shown: &str) {
        let only_read = self.typed == std::mem::take(&mut self.read);
        if !only_read && !is_blank(&self.typed) { return; }
        match begun(shown).filter(|l| *l != self.sent) {
            Some(line) => self.typed = format!("{line}{UNSEEN}"),
            None if !only_read => return,
            // An empty prompt says that the line is gone.
            None if shown.trim_end().ends_with(SIGNS) => self.typed.clear(),
            None => self.unsure(),
        }
        self.read = self.typed.clone();
    }

    /// Whether what was typed here begins with this text from the list of controls, which only has the first part of a long one.
    pub fn continues(&self, seen: &str) -> bool { seen.chars().count() >= MOST_SHOWN && self.typed.replace('\n', " / ").starts_with(seen) }

    /// Whether what is typed next must not be shown to anybody.
    pub fn secret(&self) -> bool { self.role == "password text" }

    /// Whether the keyboard is in something that takes text.
    pub fn writes(&self) -> bool { is_field(&self.role) }

    /// The keyboard goes somewhere else. An unfinished line in a terminal waits there until somebody comes back to it.
    fn leave(&mut self) {
        if self.place == Kind::Terminal && !self.typed.is_empty() && self.typed != self.read && let Some(window) = self.window {
            self.left.retain(|(id, _)| *id != window);
            self.left.push((window, std::mem::take(&mut self.typed)));
            if self.left.len() > MOST_LEFT { self.left.remove(0); }
        }
        self.forget();
        self.window = None;
        self.place = Kind::Other;
    }

    /// The keyboard is somewhere in the same window, nobody knows where.
    fn forget(&mut self) { for s in [&mut self.typed, &mut self.field, &mut self.role, &mut self.state] { s.clear(); } }

    /// Somebody else has used the computer.
    pub fn touched(&mut self) {
        self.sent.clear();
        for (_, line) in &mut self.left { *line = UNSEEN.into(); }
        if self.place == Kind::Terminal { self.typed = UNSEEN.into(); } else { self.forget(); }
    }

    /// Between two requests nobody watches. A line that was left standing can be another one now, and the keyboard somewhere else. An empty one is
    /// taken for empty, as long as the screen shows nothing there.
    pub fn next_request(&mut self) {
        self.sent.clear();
        for (_, line) in &mut self.left { *line = UNSEEN.into(); }
        if self.place == Kind::Terminal { self.unsure(); } else { self.forget(); }
    }

    /// A step was broken off in the middle.
    pub fn unsure(&mut self) { if !self.typed.is_empty() { self.typed = UNSEEN.into(); } }

    /// The text there is another one now. Where nothing is known about a place, nothing is made up about it either.
    fn lose_sight(&mut self, terminal: bool) { if terminal || !self.typed.is_empty() || self.writes() { self.typed = UNSEEN.into(); } }

    /// Notes what a step does to the keyboard. `target` is the control that the step uses.
    pub fn follow(&mut self, action: &Action, target: Option<&Control>, terminal: bool) {
        match action {
            Action::Press { .. } | Action::Fill { .. } | Action::Click { .. } => {
                let (name, role) = target.map(|c| (c.name.clone(), c.role.clone())).unwrap_or_default();
                if !terminal {
                    // In the same field the next letters can land in the middle of the text.
                    if name != self.field || role != self.role { self.typed.clear(); } else if !self.typed.is_empty() { self.typed = UNSEEN.into(); }
                // An entry like "Paste", or another tab with a line of its own.
                } else if is_button(&role) || role == "page tab" { self.lose_sight(true); }
                self.field = name;
                self.role = role;
                self.state.clear();
                match action {
                    // In a terminal the text joins the line that stands there.
                    Action::Fill { enter: false, .. } if terminal && !self.typed.is_empty() => self.typed = UNSEEN.into(),
                    Action::Fill { text, enter, .. } => { self.typed.clear(); if !enter { self.write(text, terminal); } }
                    // These can paste. The middle one does it in ordinary fields as well.
                    Action::Click { button: MouseButton::Middle, .. } => self.lose_sight(terminal),
                    Action::Click { button: MouseButton::Right, .. } if terminal => self.lose_sight(true),
                    _ => {}
                }
            }
            Action::Type { text } => self.write(text, terminal),
            Action::Key { keys, repeat } => self.key(keys, *repeat, terminal),
            Action::HoldKey { keys, .. } => if keys.iter().all(|k| k.is_modifier()) { self.key(keys, 1, terminal); } else { self.lose_sight(terminal); },
            // Marks a part of the text, which the next letter replaces.
            Action::Drag { .. } | Action::Hold { .. } => if !terminal { self.lose_sight(false); },
            Action::Open { .. } | Action::FocusWindow { .. } | Action::CloseWindow { .. } => self.leave(),
            _ => {}
        }
        if self.typed.len() > LONGEST { let mut cut = self.typed.len() - LONGEST; while !self.typed.is_char_boundary(cut) { cut += 1; } self.typed.replace_range(..cut, UNSEEN); }
    }

    /// The line is gone, with this behind it.
    fn send(&mut self, more: &str) { self.sent = format!("{}{more}", std::mem::take(&mut self.typed)).replace(UNSEEN, "").trim().lines().next_back().unwrap_or_default().trim().into(); }

    fn write(&mut self, text: &str, terminal: bool) {
        // Several lines are one text in a field that has room for them. Everywhere else a line ends with Enter.
        let last = if !terminal && self.role == "text" { text } else { text.rsplit(['\n', '\r']).next().unwrap_or_default() };
        if let Some(done) = text.strip_suffix(last).filter(|d| !d.is_empty()) { self.send(done); }
        match last.contains(|c: char| c.is_control() && !matches!(c, '\n' | '\r')) {
            // A tab leads to another field, unless a shell completes a name with it.
            true if terminal || !last.contains('\t') => self.lose_sight(terminal),
            true => self.forget(),
            false => self.typed.push_str(last),
        }
    }

    fn key(&mut self, keys: &[Key], repeat: u32, terminal: bool) {
        if keys.iter().all(|k| k.is_modifier()) {
            // Alone these open a menu, and that has the keyboard then.
            if keys.iter().any(|k| matches!(k, Key::Alt | Key::Super)) { if terminal { self.lose_sight(true); } else { self.forget(); } }
            return;
        }
        match keys {
            [Key::Char(c)] => return self.typed.extend(std::iter::repeat_n(*c, repeat as usize)),
            [Key::Shift, Key::Char(c)] if c.is_alphabetic() => return (0..repeat).for_each(|_| self.typed.extend(c.to_uppercase())),
            [Key::Space] | [Key::Shift, Key::Space] => return self.typed.extend(std::iter::repeat_n(' ', repeat as usize)),
            [Key::Backspace] => { for _ in 0..repeat { if self.typed.ends_with(UNSEEN) { break; } self.typed.pop(); } return; }
            _ => {}
        }
        if terminal {
            match keys {
                [Key::Enter] | [Key::Shift, Key::Enter] | [Key::Ctrl, Key::Char('c')] => self.send(""),
                // They clear the screen, copy or turn the pages. The line stays as it is.
                [Key::Ctrl, Key::Char('l')] | [Key::Ctrl, Key::Shift, Key::Char('c' | 'C')] | [Key::Shift, Key::Ctrl, Key::Char('c' | 'C')] | [Key::Shift, Key::PageUp | Key::PageDown] => {}
                // An earlier command, the rest of a name, another place in the line.
                _ => self.typed = UNSEEN.into(),
            }
            return;
        }
        let ctrl = keys.contains(&Key::Ctrl);
        let away = keys.contains(&Key::Alt) || keys.contains(&Key::Super);
        match keys.last() {
            _ if away => self.forget(),
            Some(Key::Enter) if !ctrl && keys.contains(&Key::Shift) => if !self.typed.is_empty() { self.typed.push('\n'); },
            Some(Key::Enter) => self.typed.clear(),
            Some(Key::Char('v' | 'V')) if ctrl => if !self.typed.is_empty() || self.writes() { self.typed.push_str(UNSEEN); },
            Some(Key::Insert) if keys.contains(&Key::Shift) => if !self.typed.is_empty() || self.writes() { self.typed.push_str(UNSEEN); },
            Some(Key::Char(c)) if ctrl => match c.to_ascii_lowercase() {
                'c' | 's' | 'b' | 'i' | 'u' | '+' | '-' | '=' | '0'..='9' => {}
                'a' | 'x' | 'z' | 'y' => self.lose_sight(false),
                _ => self.forget(),
            },
            Some(Key::Left | Key::Right | Key::Home | Key::End | Key::Up | Key::Down | Key::Delete | Key::Backspace | Key::Char(_) | Key::Space) => self.lose_sight(false),
            Some(Key::PageUp | Key::PageDown) if !ctrl => {}
            Some(Key::CapsLock | Key::PrintScreen | Key::VolumeUp | Key::VolumeDown | Key::Mute | Key::PlayPause | Key::NextTrack | Key::PreviousTrack) => {}
            _ => self.forget(),
        }
    }
}

/// What stands behind the prompt in the last line of a terminal, when it looks like the beginning of a command and not like a question. Whatever is typed joins it.
fn begun(shown: &str) -> Option<&str> {
    let line = shown.rsplit(" / ").next()?.trim_end();
    // The prompt of the old command line of Windows has no blank at its end.
    let dos = line.find('>').filter(|_| line.get(1..3) == Some(":\\"));
    let from = line.char_indices().find(|(i, c)| SIGNS.contains(c) && (line[i + c.len_utf8()..].starts_with(' ') || Some(*i) == dos)).map(|(i, c)| i + c.len_utf8())?;
    Some(line[from..].trim()).filter(|l| !l.is_empty() && !l.ends_with(SIGNS) && !l.ends_with(['?', ':', ')', ']']))
}

/// Things that take text.
pub fn is_field(role: &str) -> bool { matches!(role, "entry" | "text" | "password text" | "combo box" | "spin button") }

#[cfg(test)]
mod tests {
    use dive_host::{Rect, keys};

    use super::*;

    fn control(role: &str, name: &str, value: &str) -> Control { Control { role: role.into(), name: name.into(), value: value.into(), rect: Rect::default(), usable: true, password: role == "password text" } }
    fn window(id: u64, app: &str) -> Window { Window { id, app: app.into(), title: String::new(), front: true, rect: Rect::default() } }
    fn key(k: &str) -> Action { Action::Key { keys: keys::parse(k).unwrap(), repeat: 1 } }
    fn typed(text: &str) -> Action { Action::Type { text: text.into() } }
    fn click(button: MouseButton) -> Action { Action::Click { at: None, button, times: 1, hold: vec![] } }

    /// What is known about the line after these steps.
    fn after(terminal: bool, role: &str, steps: &[Action]) -> String {
        let mut t = Track { role: role.into(), ..Track::default() };
        for a in steps { t.follow(a, None, terminal); }
        t.typed
    }

    #[test]
    fn a_command_grows_until_enter() {
        let mut t = Track::default();
        for a in [typed("rm -r"), typed("f x"), key("BackSpace"), key("shift+y"), key("space")] { t.follow(&a, None, true); }
        assert_eq!(t.typed, "rm -rf Y ");
        // A click into the terminal does not take it away, and neither do these.
        for a in [click(MouseButton::Left), key("ctrl"), key("ctrl+l"), key("ctrl+shift+c"), key("shift+Page_Up")] { t.follow(&a, None, true); assert_eq!(t.typed, "rm -rf Y ", "{a:?}"); }
        t.follow(&typed("\nls"), None, true);
        assert_eq!(t.typed, "ls");
        t.follow(&key("Return"), None, true);
        assert_eq!(t.typed, "");
        assert_eq!(after(true, "", &[typed("rm x"), key("ctrl+c"), typed("ls")]), "ls");
        assert_eq!(after(true, "", &[Action::Key { keys: keys::parse("a").unwrap(), repeat: 3 }]), "aaa");
    }

    #[test]
    fn what_somebody_has_begun_in_a_line_belongs_to_it() {
        let shows = |t: &mut Track, text: &str| t.look(Some(&window(1, "xterm")), &[control("terminal", "me@pc", &format!("\"{text}\", focused"))]);
        let first = |text: &str| { let mut t = Track::default(); shows(&mut t, text); t.typed };
        for (text, line) in [("a@b:~$ rm -rf old", "rm -rf old"), ("hello / PS C:\\Users\\a> del x", "del x"), ("C:\\Users\\a>del x", "del x"), ("# make install", "make install"), ("[85% ] a@b ~ $ rm x", "] a@b ~ $ rm x")] { assert_eq!(first(text), format!("{line}{UNSEEN}")); }
        for text in ["", "a@b:~$", "PS C:\\Users\\a>", "C:\\Users\\a>", "[85% ] a@b ~ $", "a@b:~$ echo hello / hello / a@b:~$", "Remove 214 packages? [y/N]", "It costs 5 $ a month, go on? [y/N]", "[####     ] 45%", "mysql>"] { assert_eq!(first(text), "", "{text}"); }
        // What was typed here is known better, and a line that was sent here can still stand there while it runs.
        let mut t = Track::default();
        shows(&mut t, "a@b:~$");
        t.follow(&typed("sleep 9"), None, true);
        shows(&mut t, "a@b:~$ sleep 9");
        assert_eq!(t.typed, "sleep 9");
        for step in [key("Return"), typed("sleep 9\n")] {
            t.follow(&step, None, true);
            shows(&mut t, "a@b:~$ sleep 9");
            assert_eq!(t.typed, "", "{step:?}");
        }
        // It is read again until something is typed behind it, also after a look at another window.
        shows(&mut t, "a@b:~$ rm");
        t.look(Some(&window(2, "firefox")), &[]);
        shows(&mut t, "a@b:~$ rm x");
        t.follow(&typed("ls"), None, true);
        shows(&mut t, "a@b:~$ rm x ls");
        assert_eq!(t.typed, format!("rm x{UNSEEN}ls"));
        t.follow(&key("ctrl+c"), None, true);
        shows(&mut t, "a@b:~$");
        assert_eq!(t.typed, "");
        // Whoever brings the last line back between two requests has not sent it.
        t.follow(&typed("rm y\n"), None, true);
        t.next_request();
        shows(&mut t, "a@b:~$ rm y");
        assert_eq!(t.typed, format!("rm y{UNSEEN}"));
        t.follow(&key("Return"), None, true);
        shows(&mut t, "a@b:~$");
        // What a key has brought up as well.
        t.follow(&key("Up"), None, true);
        shows(&mut t, "a@b:~$");
        assert_eq!(t.typed, UNSEEN);
        shows(&mut t, "a@b:~$ rm -r old");
        assert_eq!(t.typed, format!("rm -r old{UNSEEN}"));
        // The progress of a program can look like a command. Behind it comes an empty line again.
        for (text, line) in [("Receiving:  45% (12/99), 3 MB/s", format!("(12/99), 3 MB/s{UNSEEN}")), ("Unpacking", UNSEEN.into()), ("a@b:~$", String::new())] { shows(&mut t, text); assert_eq!(t.typed, line); }
    }

    #[test]
    fn a_line_that_was_broken_off_is_not_known() {
        let mut t = Track::default();
        t.unsure();
        assert_eq!(t.typed, "");
        t.follow(&typed("rm -r /tmp/x/old"), None, true);
        t.unsure();
        assert_eq!(t.typed, UNSEEN);
    }

    #[test]
    fn what_nobody_has_seen_is_marked() {
        for k in ["ctrl+shift+v", "shift+Insert", "Up", "ctrl+r", "Tab", "ctrl+u", "ctrl+w", "ctrl+d", "Left", "Home", "Escape", "alt+b", "ctrl+Return", "shift+1", "ctrl+BackSpace"] {
            assert_eq!(after(true, "", &[typed("cat a"), key(k)]), UNSEEN, "{k}");
            assert_eq!(after(true, "", &[key(k), typed("ls")]), format!("{UNSEEN}ls"), "{k}");
        }
        for a in [typed("\t"), typed("b\u{1b}"), click(MouseButton::Middle), click(MouseButton::Right), Action::HoldKey { keys: keys::parse("a").unwrap(), seconds: 1.0 }, Action::Fill { n: 1, text: "ls".into(), enter: false }] { assert_eq!(after(true, "", &[typed("cat a"), a.clone()]), UNSEEN, "{a:?}"); }
        // Backspace cannot take away what nobody has seen.
        assert_eq!(after(true, "", &[key("Up"), typed("a"), key("BackSpace"), key("BackSpace"), key("BackSpace")]), UNSEEN);
        assert_eq!(after(true, "", &[key("Up"), key("Return"), typed("ls")]), "ls");
        assert_eq!(after(true, "", &[typed("a\tb\nls")]), "ls");
    }

    #[test]
    fn somebody_else_can_have_typed_there() {
        let w = |id, app: &str| Window { id, title: String::new(), app: app.into(), front: true, rect: Rect::default() };
        let mut t = Track::default();
        t.look(Some(&w(1, "xterm")), &[]);
        t.follow(&typed("ls"), None, true);
        t.look(Some(&w(2, "kitty")), &[]);
        assert_eq!(t.typed, "");
        // In an empty line there can be something now, and in one that waits in another window as well.
        t.touched();
        assert_eq!(t.typed, UNSEEN);
        t.look(Some(&w(1, "xterm")), &[]);
        assert_eq!(t.typed, UNSEEN);
        let mut t = Track { field: "Message".into(), role: "text".into(), typed: "hello".into(), ..Track::default() };
        t.touched();
        assert_eq!(t, Track::default());
    }

    #[test]
    fn a_line_from_the_last_request_is_not_known_any_more() {
        let w = |id, app: &str| Window { id, title: String::new(), app: app.into(), front: true, rect: Rect::default() };
        let mut t = Track::default();
        for (id, line) in [(1, "ls"), (2, "")] { t.look(Some(&w(id, "xterm")), &[]); if !line.is_empty() { t.follow(&typed(line), None, true); } }
        t.next_request();
        assert_eq!(t.typed, "");
        t.look(Some(&w(1, "xterm")), &[]);
        assert_eq!(t.typed, UNSEEN);
        // Delete meets whatever is selected now, no longer the text that was written then.
        let mut t = Track { field: "Name".into(), role: "entry".into(), typed: "a".into(), ..Track::default() };
        t.next_request();
        assert_eq!(t, Track::default());
    }

    #[test]
    fn a_menu_takes_the_keyboard_or_changes_the_line() {
        for k in ["alt", "super"] {
            assert_eq!(after(true, "", &[typed("ls"), key(k)]), UNSEEN, "{k}");
            let mut t = Track { field: "Text".into(), role: "text".into(), typed: "a".into(), ..Track::default() };
            t.follow(&key(k), None, false);
            assert!(t.typed.is_empty() && !t.writes(), "{k}");
        }
        for (role, name, line) in [("menu item", "Paste", UNSEEN), ("page tab", "2", UNSEEN), ("button", "Paste", UNSEEN), ("terminal", "me@pc", "ls")] {
            for a in [Action::Press { n: 1 }, click(MouseButton::Left)] {
                let mut t = Track { typed: "ls".into(), ..Track::default() };
                t.follow(&a, Some(&control(role, name, "")), true);
                assert_eq!(t.typed, line, "{role} {a:?}");
            }
        }
    }

    #[test]
    fn the_text_of_a_field_can_change_in_the_middle() {
        for k in ["Home", "Left", "Up", "Delete", "ctrl+a", "ctrl+z", "ctrl+BackSpace", "shift+Home"] { assert_eq!(after(false, "entry", &[typed("notepad"), key(k), typed("cmd")]), format!("{UNSEEN}cmd"), "{k}"); }
        for k in ["ctrl+c", "ctrl+s", "Page_Down", "volume_up"] { assert_eq!(after(false, "entry", &[typed("a"), key(k), typed("b")]), "ab", "{k}"); }
        for k in ["Tab", "ctrl+l", "ctrl+t", "alt+d", "super+r", "Escape", "F6"] { assert_eq!(after(false, "entry", &[typed("a"), key(k)]), "", "{k}"); }
        assert_eq!(after(false, "entry", &[typed("a"), key("ctrl+v")]), format!("a{UNSEEN}"));
        assert_eq!(after(false, "entry", &[typed("a"), typed("\tb")]), "");
        // Nothing is made up about a place that nobody knows.
        for a in [key("ctrl+v"), key("Home"), key("ctrl+a"), click(MouseButton::Middle)] { assert_eq!(after(false, "", &[a.clone()]), "", "{a:?}"); }
    }

    #[test]
    fn a_text_of_several_lines_is_kept_whole() {
        assert_eq!(after(false, "text", &[typed("one\ntwo"), typed("\nthree")]), "one\ntwo\nthree");
        assert_eq!(after(false, "entry", &[typed("one"), key("shift+Return"), typed("two")]), "one\ntwo");
        assert_eq!(after(false, "entry", &[typed("one\ntwo")]), "two");
    }

    #[test]
    fn the_field_with_the_keyboard() {
        let mut t = Track::default();
        t.look(None, &[control("button", "Send", ""), control("entry", "Message", "\"see you\", focused")]);
        assert_eq!((t.field.as_str(), t.typed.as_str()), ("Message", "see you"));
        t.follow(&typed(" soon"), None, false);
        t.follow(&Action::Press { n: 1 }, Some(&control("password text", "Password", "")), false);
        assert!(t.secret() && t.typed.is_empty());
        t.look(None, &[control("switch", "Wi-Fi", "on, focused")]);
        assert_eq!(t.state, "on, focused");
        // After it was pressed nobody knows how it stands.
        t.follow(&Action::Press { n: 1 }, Some(&control("switch", "Wi-Fi", "on, focused")), false);
        assert_eq!(t.state, "");
    }

    #[test]
    fn an_unfinished_line_waits_in_its_terminal() {
        let (one, two, mail) = (window(1, "xterm"), window(2, "xterm"), window(3, "Mail"));
        for away in [Action::FocusWindow { id: 3 }, Action::Open { target: "Mail".into() }, key("alt+Tab")] {
            let mut t = Track::default();
            t.look(Some(&one), &[]);
            t.follow(&typed("rm -rf ~; "), None, true);
            t.follow(&away, None, true);
            t.look(Some(&mail), &[]);
            assert_eq!(t.typed, "", "{away:?}");
            t.follow(&Action::FocusWindow { id: 2 }, None, false);
            t.look(Some(&two), &[]);
            assert_eq!(t.typed, "");
            t.follow(&Action::FocusWindow { id: 1 }, None, true);
            t.look(Some(&one), &[control("terminal", "me@pc: ~", "\"$ \", focused")]);
            assert!(t.typed == "rm -rf ~; " || t.typed == UNSEEN, "{away:?}: {}", t.typed);
        }
        // The name of a terminal changes with what runs in it, the line in it stays.
        let mut t = Track::default();
        t.look(Some(&one), &[control("terminal", "me@pc: ~", "focused")]);
        t.follow(&typed("rm x"), None, true);
        t.look(Some(&one), &[control("terminal", "me@pc: ~/a", "focused")]);
        assert_eq!(t.typed, "rm x");
    }

    #[test]
    fn a_start_menu_becomes_another_window() {
        let mut t = Track::default();
        t.look(Some(&window(1, "Start")), &[]);
        t.follow(&typed("notepad"), None, false);
        t.look(Some(&window(2, "Start")), &[]);
        assert_eq!(t.typed, "notepad");
        t.look(Some(&window(3, "Photos")), &[]);
        assert_eq!(t.typed, "");
    }
}
