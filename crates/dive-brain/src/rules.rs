//! What is certain about a step without asking a model. See docs/APPROVALS.md.
//!
//! The rules are code. Nothing that a model says can overrule them.

use dive_host::{Media, MouseButton, Power, keys::Key};
use dive_proto::{Effect, Undo};
use serde::{Deserialize, Serialize};

use crate::{action::{Action, FileStep}, facts::{Facts, Rest}, harm, names::{self, Clear}, places::{self, Leads}, secrets, shell, track::{Track, UNSEEN, is_blank, is_field}, verdict::{Could, Known}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    /// It does not happen in any mode, and the model is told why.
    Never(&'static str),
    Known(Known),
}

/// The place where a step lands.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub app: String,
    pub window: String,
    /// The control under the pointer or behind the number.
    pub role: String,
    pub control: String,
    pub value: String,
    /// Name and kind of the control that has the keyboard.
    pub field: String,
    pub field_role: String,
    /// Text typed there since the last Enter.
    pub typed: String,
    /// What stands beside the control, for example the question in a dialog.
    pub near: String,
}

const OPEN: Ruling = Ruling::Known(Known::NOTHING);
const LOOK: Ruling = Ruling::Known(Known::LOOK);
const MILD: Ruling = Ruling::Known(Known::MILD);
const EDIT: Ruling = Ruling::Known(Known::EDIT);
const OURS: Ruling = Ruling::Never(NOT_OURS);
pub const NOT_OURS: &str = "Orion Dive itself is only changed by the user, in its own window";
const SECRET: Ruling = Ruling::Never("this reads stored passwords or keys, which is never allowed");
const NO_FIELD: Ruling = Ruling::Never("only a field can be filled, this is something to press");
const PASSWORD: Ruling = Ruling::Never("password fields are filled in by the user, ask them");

/// Whether the answer can be another one when something new has appeared on the screen.
pub fn depends_on_place(action: &Action, track: &Track) -> bool {
    match action {
        Action::Click { .. } | Action::Drag { .. } | Action::Hold { .. } | Action::CloseWindow { .. } => true,
        // In a field letters are only letters. Elsewhere they can press and start things.
        Action::Type { text } => !(track.writes() || (track.role == "terminal" && !counts_alone(&track.typed, text))) || text.contains(char::is_control),
        Action::Key { keys, .. } | Action::HoldKey { keys, .. } if keys.contains(&Key::Alt) => true,
        Action::Key { keys, .. } | Action::HoldKey { keys, .. } => {
            let chord = keys.iter().any(|k| matches!(k, Key::Ctrl | Key::Alt | Key::Super));
            match keys.last() { Some(Key::Char(c)) => !chord || matches!(c.to_ascii_lowercase(), 'w' | 'q' | 'd'), Some(k) => matches!(k, Key::Enter | Key::Space | Key::Delete | Key::Backspace | Key::Insert | Key::F(_)), None => false }
        }
        _ => false,
    }
}

fn known(effect: Effect, undo: Undo) -> Ruling { Ruling::Known(Known::new(effect, undo)) }

pub fn rule(action: &Action, at: &Place, windows: bool) -> Ruling {
    // The wheel turns what has a value and stands under the pointer.
    let turns = matches!(action, Action::Scroll { .. }) && matches!(at.role.as_str(), "slider" | "spin button" | "combo box");
    if !turns && matches!(action, Action::Facts { .. } | Action::Screenshot | Action::Zoom { .. } | Action::Pointer | Action::Move { .. } | Action::Wait { .. } | Action::Scroll { .. } | Action::Ask { .. } | Action::Job(_) | Action::Memory(_) | Action::FocusWindow { .. }) { return LOOK; }
    let terminal = names::is_terminal(&at.app);
    match action {
        Action::Sound { percent: None, muted: None } => return LOOK,
        Action::Sound { .. } | Action::Media(Media::PlayPause | Media::Next | Media::Previous) => return EDIT,
        Action::Power(p) => return power(*p),
        Action::Open { target } => return open(target),
        Action::Run { command } => return command_line(command, windows),
        Action::Files(step) => return files(step),
        _ => {}
    }
    if names::is_ours(&at.app) { return OURS; }
    match action {
        Action::Scroll { .. } => EDIT,
        Action::CloseWindow { .. } => close(at),
        Action::Press { .. } => press(&at.app, &at.role, &at.control, &at.value),
        // Programs in a terminal can have buttons as well, which nobody can name, and some buttons of the mouse paste there.
        Action::Click { .. } if terminal => OPEN,
        // A key that is held is a key that is pressed.
        Action::Click { hold, .. } if !hold.iter().all(|k| k.is_modifier()) => OPEN,
        Action::Click { button, times, hold, .. } => {
            // Several clicks, or one with a key held, mark something here. On everything else they press it all the same, also on "Log out" in a menu that is a list.
            let marks = matches!(at.role.as_str(), "entry" | "text") || (matches!(at.role.as_str(), "list item" | "tree item" | "table cell" | "icon") && (names::is_file_manager(&at.app) || !names::may_act(&at.control)));
            match (button, times) {
                // Opens a menu.
                (MouseButton::Right, _) => LOOK,
                (MouseButton::Middle, _) => if at.role == "link" { press(&at.app, &at.role, &at.control, &at.value) } else { OPEN },
                // Windows hides the ends of file names, a picture and a program can look the same there.
                (MouseButton::Left, 2..) if marks => if names::is_program_file(&at.control) || (windows && (at.app.is_empty() || names::is_file_manager(&at.app))) { OPEN } else { LOOK },
                (MouseButton::Left, _) if marks && !hold.is_empty() => LOOK,
                (MouseButton::Left, _) => press(&at.app, &at.role, &at.control, &at.value),
            }
        }
        Action::Fill { text, enter, .. } => {
            if at.role == "password text" { return PASSWORD; }
            // It begins with a click in the middle.
            if is_button(&at.role) || matches!(at.role.as_str(), "link" | "menu" | "page tab" | "list item" | "tree item" | "icon" | "slider") { return NO_FIELD; }
            if at.role == "table cell" && names::is_browser(&at.app) { return OPEN; }
            // There the text joins the line that stands there already.
            if terminal && !at.typed.trim().is_empty() && (*enter || text.contains(['\n', '\r'])) { return OPEN; }
            typing(&at.control, &at.role, at, "", text, *enter, windows)
        }
        Action::Type { text } => {
            if at.field_role == "password text" { return PASSWORD; }
            if !terminal {
                // A blank presses the button that has the keyboard, like Enter.
                if is_button(&at.field_role) && text.contains([' ', '\n', '\r']) { return press(&at.app, &at.field_role, &at.field, &at.value); }
                // A tab leads to somewhere that nobody has seen.
                if text.contains('\t') && !names::is_editor(&at.app) { return OPEN; }
                if letters_act(at, text) { return OPEN; }
            }
            typing(&at.field, &at.field_role, at, &at.typed, text, false, windows)
        }
        Action::Key { keys, .. } | Action::HoldKey { keys, .. } => {
            let once = key(keys, at, terminal, windows);
            // The second Enter meets what the first one has opened.
            let more = matches!(action, Action::Key { repeat: 2.., .. } | Action::HoldKey { .. }) && matches!(keys.last(), Some(Key::Enter | Key::Space));
            if more && matches!(once, LOOK | MILD) { OPEN } else { once }
        }
        // In a terminal it marks text. One that ends where it began is a click.
        Action::Drag { from, to } => if terminal && (from.0 - to.0).abs().max((from.1 - to.1).abs()) > 8 { LOOK } else { OPEN },
        Action::Hold { down: true } if !terminal => press(&at.app, &at.role, &at.control, &at.value),
        _ => OPEN,
    }
}

/// Locking loses nothing, and whoever wants it wants nobody to work there any more. After the others nobody can wake the computer from outside.
fn power(p: Power) -> Ruling { Ruling::Known(Known { critical: Some(false), ..Known::new(Effect::Power, if p == Power::Lock { Undo::Easy } else { Undo::Never }) }) }

fn files(step: &FileStep) -> Ruling {
    let (from, to): (&[String], Option<&String>) = match step { FileStep::Move { from, to } | FileStep::Copy { from, to } => (from, Some(to)), FileStep::Trash { from } => (from, None), FileStep::NewFolder { to } => (&[], Some(to)), FileStep::Undo => return EDIT };
    let all = || from.iter().chain(to);
    if all().any(|p| secrets::names_our_folder(p) || secrets::names_our_program(p)) { return OURS; }
    if all().any(|p| secrets::names_a_secret_place(p)) { return SECRET; }
    let effect = if matches!(step, FileStep::Trash { .. }) { Effect::Delete } else { Effect::Change };
    let critical = if from.iter().any(|p| harm::is_everything(p) || harm::is_system(p)) && !matches!(step, FileStep::Copy { .. }) { Some(true) } else { None };
    Ruling::Known(Known { critical, ..Known::new(effect, Undo::Easy) })
}

pub fn is_button(role: &str) -> bool { matches!(role, "push button" | "button" | "toggle button" | "check box" | "radio button" | "menu item" | "check menu item" | "radio menu item" | "switch" | "push button menu") }

fn press(app: &str, role: &str, name: &str, value: &str) -> Ruling {
    if role == "button" && names::opens_power_menu(app, name) { return LOOK; }
    match role {
        "page tab" | "menu" | "entry" | "text" | "password text" | "combo box" => return LOOK,
        "link" => {}
        _ => if names::connects(name).is_some_and(|normal| is_on(value) == normal) { return Ruling::Known(harm::CUT_OFF); },
    }
    match names::clear(name) {
        Some(Clear::Safe) => LOOK,
        Some(Clear::Plays) => EDIT,
        Some(Clear::Sends) => known(Effect::Send, Undo::Never),
        Some(Clear::Pays) => known(Effect::Pay, Undo::Hard),
        Some(Clear::Deletes) => known(Effect::Delete, Undo::Never),
        Some(Clear::SwitchesOff) => known(Effect::Power, Undo::Never),
        // Many pages have buttons that are only text for everybody else.
        None => if matches!(role, "link" | "list item" | "tree item" | "table cell" | "icon" | "label" | "heading" | "paragraph" | "static" | "status bar") && !name.trim().is_empty() && !names::may_act(name) && !names::is_program_file(name) { MILD } else { OPEN },
    }
}

/// Outside of a field letters choose something, press it, or are the short way to a command. In a web page that also goes for whole words.
fn letters_act(at: &Place, text: &str) -> bool {
    if names::is_editor(&at.app) || names::starts_things(&at.app, &at.window, &at.field) { return false; }
    let few = text.chars().count() < 3;
    match at.field_role.as_str() {
        "" => few && at.typed.is_empty(),
        "link" | "menu" | "page tab" | "slider" => true,
        "list item" | "tree item" | "table cell" | "icon" if names::is_browser(&at.app) => true,
        "list item" | "tree item" | "icon" => few && !names::is_file_manager(&at.app),
        role => is_button(role),
    }
}

/// The state of a switch or a box, as the systems report it.
pub fn is_on(value: &str) -> bool { dive_host::says(value, "on") }

/// Whether the line in a terminal is so short that it may be no command. Many programs take an answer without Enter, and others do something on every letter or
/// two: "dd" throws changes away in some of them. Q only leaves them.
pub fn counts_alone(typed: &str, text: &str) -> bool {
    let line = format!("{}{text}", typed.replace(UNSEEN, ""));
    match line.trim_matches(' ') { "" | "q" | "Q" => false, t if t.contains(char::is_control) => false, t => t.chars().count() == 1 || (t.chars().count() < 4 && lines("", t, cfg!(windows)) != LOOK) }
}

/// Text that goes into a field, with or without an Enter in it or after it.
fn typing(field: &str, role: &str, at: &Place, before: &str, text: &str, enter: bool, windows: bool) -> Ruling {
    let ends = enter || text.contains(['\n', '\r']);
    if text.contains(|c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) { return OPEN; }
    if names::is_terminal(&at.app) { return if ends { lines(before, text, windows) } else if counts_alone(before, text) { OPEN } else { EDIT }; }
    // What the first Enter opens gets the rest.
    let several = text.replace("\r\n", "\n").matches(['\n', '\r']).count() + usize::from(enter) > 1;
    if ends && names::starts_things(&at.app, &at.window, field) {
        let what = starts(&format!("{before}{text}"), names::runs_lines(&at.app), windows);
        // The bar of a file manager also starts what lies in the folder that is open, by its name alone.
        return if several || (what == LOOK && names::is_file_manager(&at.app) && names::is_address(field)) { OPEN } else { what };
    }
    let searches = names::only_searches(field, role);
    if !ends { return if searches { LOOK } else if names::is_recipient(field) { Ruling::Known(Known { asked: None, ..Known::EDIT }) } else { EDIT }; }
    if searches && !several { return leads_to(before, text); }
    // Everywhere else a line with Enter behind it may be a message, also the first one of several. Kate has a terminal below the text.
    if names::is_editor(&at.app) && (role == "text" || (role.is_empty() && !enter && !text.ends_with(['\n', '\r']) && !at.app.eq_ignore_ascii_case("kate"))) { EDIT } else { OPEN }
}

/// A line that is carried out like in the "Run" window of a desktop: a program, a file, an address or a whole command. `runs` where several words are a command.
fn starts(line: &str, runs: bool, windows: bool) -> Ruling {
    let t = line.trim();
    // An empty line can hold what was started last time.
    if t.is_empty() || t.contains("[unseen") { return OPEN; }
    if names::clear(t) == Some(Clear::SwitchesOff) { return power(Power::Shutdown); }
    match command_line(t, windows) {
        // The name of a program, the way people type it.
        OPEN if t.chars().all(|c| c.is_alphanumeric() || c == ' ') && !harm::is_command(t) && !(runs && t.contains(' ')) => LOOK,
        ruling => ruling,
    }
}

fn leads_to(before: &str, text: &str) -> Ruling {
    let t = format!("{before}{text}");
    let t = t.trim();
    if t.contains("[unseen") { return OPEN; }
    address(t).map_or(LOOK, |a| open(&a))
}

fn is_scheme(s: &str) -> bool { s.len() > 1 && s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) }

/// What a browser goes to instead of searching for it: a path, something with a scheme, or the name of a computer. Blanks may follow.
pub fn address(t: &str) -> Option<String> {
    // These are words for a search engine.
    const SEARCHES: &[&str] = &["site", "inurl", "intitle", "intext", "allinurl", "allintitle", "allintext", "filetype", "ext", "define", "related", "cache", "before", "after", "source", "from", "to", "in", "is", "type", "author", "lang", "language", "user", "repo", "org", "label", "subject", "tag"];
    // A blank behind these does not make a search out of them.
    const ALWAYS: &[&str] = &["javascript", "data", "vbscript", "file", "view-source", "about", "chrome", "edge"];
    if t.starts_with(['/', '\\', '~']) || t.get(1..3).is_some_and(|c| c == ":\\" || c == ":/") { return Some(t.into()); }
    if let Some((name, rest)) = t.split_once(':') && is_scheme(name) {
        let port = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) { return Some(format!("https://{t}")); }
        let low = name.to_lowercase();
        let search = SEARCHES.contains(&low.as_str()) || rest.is_empty() || rest.starts_with(char::is_whitespace);
        return (ALWAYS.contains(&low.as_str()) || !search).then(|| t.into());
    }
    let first = t.split(char::is_whitespace).next()?;
    let host = first.split(['/', '?', '#', ':']).next()?;
    let named = host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
    ((named && first.len() > host.len()) || (t == first && (named || first.len() > host.len()))).then(|| format!("https://{t}"))
}

/// Everything that a terminal carries out after this text.
fn lines(before: &str, text: &str, windows: bool) -> Ruling {
    let all = format!("{before}{text}");
    let mut worst: Option<Ruling> = None;
    for line in all.split(['\n', '\r']).map(str::trim).filter(|l| !l.is_empty()) {
        let now = command_line(line, windows);
        if matches!(now, Ruling::Never(_)) { return now; }
        // What was fetched, pasted or completed can make another command out of it, and the old command line of Windows does not know `-WhatIf` and `'`.
        let unsure = line.contains("[unseen") || line.contains(char::is_control) || (windows && (shell::trusts_whatif(line) || shell::quotes_only_there(line)));
        let now = if unsure { harm::surely(&harm::readable(line), windows).map_or(OPEN, Ruling::Known) } else { now };
        worst = Some(match worst { None | Some(LOOK) => now, Some(w) if now == LOOK || now == w => w, _ => OPEN });
    }
    // An empty line can be the answer to a question of the program that runs there.
    worst.unwrap_or(OPEN)
}

fn command_line(command: &str, windows: bool) -> Ruling {
    let command = &*harm::readable(command);
    let reads = shell::only_reads(command, windows);
    if secrets::names_our_folder(command) || (secrets::names_our_program(command) && !reads) || harm::ends_us(command, windows) { return OURS; }
    if secrets::names_a_secret_place(command) && !(reads && places::only_names(command, windows)) { return SECRET; }
    if reads { return if secrets::might_show_a_secret(command) { OPEN } else { LOOK }; }
    if harm::only_tightens(command, windows) { return Ruling::Known(Known { critical: Some(false), ..Known::new(Effect::Change, Undo::Easy) }); }
    harm::surely(command, windows).map_or(OPEN, Ruling::Known)
}

fn close(at: &Place) -> Ruling { if names::is_unsaved(&at.window) || names::is_terminal(&at.app) { OPEN } else { LOOK } }

fn open(target: &str) -> Ruling {
    let t = target.trim();
    if secrets::names_our_folder(t) { return OURS; }
    if names::clear(t) == Some(Clear::SwitchesOff) { return power(Power::Shutdown); }
    let low = t.to_lowercase();
    // Whoever is asked for a file over the network gets to know who asks.
    let far = |p: &str| p.starts_with("//") || p.starts_with("\\\\");
    if far(&low) || low.strip_prefix("file:").is_some_and(|p| far(p) && !p[2..].starts_with(['/', '\\']) && p.get(3..4) != Some(":")) { return OPEN; }
    if let Some(rest) = low.strip_prefix("https://").or(low.strip_prefix("http://")) { return web(rest); }
    if ["mailto:", "ms-settings:", "about:"].iter().any(|s| low.starts_with(s)) { return if low.contains("attach") { OPEN } else { LOOK }; }
    let scheme = low.split_once(':').is_some_and(|(s, _)| is_scheme(s));
    if (scheme && !low.starts_with("file:")) || names::is_program_file(&low) { return OPEN; }
    if secrets::names_a_secret_place(t) { return SECRET; }
    if secrets::might_show_a_secret(t) { OPEN } else { LOOK }
}

/// An address of the web without `https://`.
fn web(rest: &str) -> Ruling {
    if !leads_only_there(rest) { return OPEN; }
    // Browsers take one for the other.
    let rest = &rest.replace('\\', "/");
    let (path, values) = rest.split_once(['?', '#']).unwrap_or((rest, ""));
    let host = path.split(['/', ':']).next().unwrap_or_default();
    let far = path.split_once('/').is_some_and(|(_, page)| !page.trim_matches('/').is_empty());
    // The words of an address reach whoever runs the place. At home an address can be a switch.
    if (!(values.is_empty() && path.len() <= 90) && !names::is_well_known(host)) || (far && names::is_at_home(host)) { MILD } else { LOOK }
}

/// An address without anything that could carry data out or set something off: no parameters, except the words of a search.
fn leads_only_there(address: &str) -> bool {
    const PLAIN: &[&str] = &["q", "query", "search", "search_query", "s", "k", "p", "hl", "gl", "lang", "tbm", "udm", "ia", "iax", "page", "v", "list", "t", "tab", "title", "sort", "order", "view", "id"];
    let (path, rest) = address.split_once(['?', '#']).unwrap_or((address, ""));
    if path.contains('@') || path.len() > 200 || rest.len() > 300 { return false; }
    // Some places send whoever comes with an address on to it.
    if ["://", "%3a%2f", "%3a//"].iter().any(|s| address.contains(s)) { return false; }
    if ["unsubscribe", "logout", "log-out", "signout", "sign-out", "delete", "remove", "confirm", "verify", "accept", "approve", "checkout", "activate", "revoke", "cancel"].iter().any(|w| path.contains(w)) { return false; }
    if path.split_once('/').is_some_and(|(_, file)| names::is_program_file(file)) { return false; }
    rest.split('&').filter(|p| !p.is_empty()).all(|p| match p.split_once('=') { Some((name, value)) => value.is_empty() || PLAIN.contains(&name), None => !p.contains('/') })
}

fn key(keys: &[Key], at: &Place, terminal: bool, windows: bool) -> Ruling {
    let has = |k: Key| keys.contains(&k);
    let (ctrl, shift, alt, sup) = (has(Key::Ctrl), has(Key::Shift), has(Key::Alt), has(Key::Super));
    let Some(last) = keys.last().copied() else { return LOOK };
    // Letters choose a file in a file manager, they do not write.
    let writes = is_field(&at.field_role) || (at.field_role.is_empty() && !at.typed.is_empty() && !names::is_file_manager(&at.app));
    match last {
        Key::Enter if terminal && !ctrl && !alt => lines(&at.typed, "\n", windows),
        Key::Enter | Key::Space if is_button(&at.field_role) && !ctrl && !alt => press(&at.app, &at.field_role, &at.field, &at.value),
        Key::Enter if ctrl || alt => OPEN,
        // A new line in a text, in other places the way to a private window or to the item before.
        Key::Enter if shift => if at.field_role == "text" || names::is_editor(&at.app) { EDIT } else { OPEN },
        Key::Enter => typing(&at.field, &at.field_role, at, &at.typed, "", true, windows),
        Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::PageUp | Key::PageDown if matches!(at.field_role.as_str(), "slider" | "spin button" | "combo box" | "radio button") => EDIT,
        // In a text these move the line or put something in.
        Key::Up | Key::Down | Key::Left | Key::Right if alt && !sup && (names::is_editor(&at.app) || names::is_office(&at.app)) => EDIT,
        Key::Tab if !ctrl && !alt && !sup && names::is_editor(&at.app) && matches!(at.field_role.as_str(), "text" | "") => EDIT,
        Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::Tab | Key::Escape | Key::Shift | Key::Ctrl | Key::Alt | Key::AltGr | Key::Super | Key::Menu | Key::CapsLock | Key::PrintScreen => LOOK,
        Key::VolumeUp | Key::VolumeDown | Key::Mute | Key::PlayPause | Key::NextTrack | Key::PreviousTrack => EDIT,
        Key::F(4) if alt || ctrl => close(at),
        // Where nothing is loaded again it runs the program that is being written.
        Key::F(5) if !names::is_browser(&at.app) && !names::is_file_manager(&at.app) => OPEN,
        // F8 starts deleting in some file managers, F9 and F10 run things in others.
        Key::F(n) => if matches!(n, 1..=3 | 5 | 6 | 11 | 12) && !ctrl && !alt { LOOK } else { OPEN },
        // With Ctrl as well a browser asks what it shall forget.
        Key::Delete | Key::Backspace if names::is_file_manager(&at.app) && !writes => match last { Key::Delete if shift && !ctrl => known(Effect::Delete, Undo::Never), Key::Backspace if !ctrl && !sup => LOOK, _ => OPEN },
        Key::Delete | Key::Backspace => if ctrl && alt { OPEN } else if writes || terminal { EDIT } else if shift && !ctrl { known(Effect::Delete, Undo::Never) } else { OPEN },
        // What is in the clipboard is not known here, and a terminal would run it.
        Key::Insert => if terminal { OPEN } else { EDIT },
        Key::Space => if writes || terminal { EDIT } else { OPEN },
        Key::Char(c) => letter(c.to_ascii_lowercase(), [ctrl, shift, alt, sup], at, terminal, writes, windows),
    }
}

fn letter(c: char, [ctrl, shift, alt, sup]: [bool; 4], at: &Place, terminal: bool, writes: bool, windows: bool) -> Ruling {
    // On Linux some desktops end the session with an M, and with Shift the others do something else.
    if sup { return match c { 'l' => power(Power::Lock), 'm' if !windows => OPEN, _ if shift && !windows => OPEN, 'r' | 'x' | 'd' | 'e' | 's' | 'i' | 'm' | 'a' | '1'..='9' => LOOK, _ => OPEN }; }
    if ctrl && alt { return if c == 't' { LOOK } else { OPEN }; }
    // Where nothing stands that it could cut, the K may end what is selected.
    if terminal && ctrl { return match c { 'c' if shift => LOOK, 'w' if shift => OPEN, 'k' if is_blank(&at.typed) => OPEN, 'l' | 'a' | 'e' | 'u' | 'k' | 'w' | 'r' | 't' | 'f' => EDIT, _ => OPEN }; }
    if ctrl { return match c {
        _ if shift && names::calls(&at.app) => OPEN,
        'l' | 'r' | 't' | '+' | '-' | '=' | '0'..='9' if names::is_office(&at.app) => EDIT,
        // The N makes a folder in a file manager.
        'a' | 'n' | 'p' if shift && (names::is_office(&at.app) || names::is_file_manager(&at.app)) => EDIT,
        'c' | 'f' | 'g' | 'h' | 'l' | 't' | 'n' | 'a' | 'r' | 'p' | 'o' | '+' | '-' | '=' | '0'..='9' if !shift || matches!(c, 'n' | 'r' | 'a' | 'c' | 'p' | 't') => LOOK,
        'v' | 'x' | 'z' | 'y' | 'b' | 'i' | 'u' | 's' => EDIT,
        'w' | 'q' => close(at),
        _ => OPEN,
    }; }
    // The underlined letter of a button or a menu presses it.
    if alt { return if terminal { EDIT } else { OPEN }; }
    // A single letter is text in a field and a command everywhere else.
    let text = if terminal { !counts_alone(&at.typed, &c.to_string()) } else { writes };
    if text { EDIT } else { OPEN }
}

/// The same after a look at where the paths of the step really lead.
pub fn with_leads(ruling: Ruling, leads: Leads) -> Ruling {
    match leads { _ if matches!(ruling, Ruling::Never(_)) => ruling, Leads::Ours => OURS, Leads::Secret => SECRET, Leads::Unclear if ruling == LOOK => OPEN, _ => ruling }
}

/// Files that were made during the request can go again, whatever the way. That says nothing about what else the command does.
pub fn with_facts(known: Known, found: &Facts) -> Known {
    if known.effect != Could::Be(Effect::Delete) { return known; }
    let known = Known { undo: if found.elsewhere { Some(Undo::Never) } else { known.undo }, critical: if found.everything { Some(true) } else { known.critical }, ..known };
    if !found.fresh || known.critical == Some(true) { return known; }
    match found.rest {
        Rest::Nothing => Known { undo: Some(Undo::Easy), critical: Some(false), ..known },
        Rest::Unknown => Known { undo: None, critical: None, ..known },
        Rest::Sure => known,
    }
}

#[cfg(test)]
mod tests {
    use dive_host::keys;

    use super::*;

    fn place(app: &str, role: &str, control: &str) -> Place { Place { app: app.into(), role: role.into(), control: control.into(), ..Place::default() } }
    fn field(app: &str, role: &str, name: &str, typed: &str) -> Place { Place { app: app.into(), field: name.into(), field_role: role.into(), typed: typed.into(), ..Place::default() } }
    fn on(action: Action, at: &Place) -> Ruling { rule(&action, at, false) }
    fn run(c: &str) -> Ruling { on(Action::Run { command: c.into() }, &Place::default()) }
    fn push(role: &str, control: &str) -> Ruling { on(Action::Press { n: 1 }, &place("", role, control)) }
    fn chord(k: &str, at: &Place) -> Ruling { on(Action::Key { keys: keys::parse(k).unwrap(), repeat: 1 }, at) }
    fn open_it(t: &str) -> Ruling { on(Action::Open { target: t.into() }, &Place::default()) }
    fn write(t: &str, at: &Place) -> Ruling { on(Action::Type { text: t.into() }, at) }

    #[test]
    fn lines_that_start_something() {
        let start = |t: &str| rule(&Action::Type { text: t.into() }, &field("Start", "entry", "Search box", ""), true);
        for t in ["notepad\n", "Visual Studio Code\n", "bluetooth\n", "whoami\n"] { assert_eq!(start(t), LOOK, "{t}"); }
        for t in ["winget install firefox\n", "cmd /c x\n", "calc.exe\n", "wsl\n", "sleep\n", "sign out\n", "notepad\n\n", "notepad\nyes\n"] { assert_ne!(start(t), LOOK, "{t}"); }
        for t in ["logoff\n", "shut down\n", "إعادة التشغيل\n"] { assert_eq!(start(t), power(Power::Shutdown), "{t}"); }
        // Some launchers take a line of plain words for a command.
        let launch = |app: &str, t: &str| rule(&Action::Type { text: t.into() }, &field(app, "", "", ""), false);
        assert_eq!([launch("rofi", "kubectl delete namespace prod\n"), launch("krunner", "firefox\n"), launch("gnome-shell", "text editor\n"), launch("plasmashell", "suspend\n")], [OPEN, LOOK, LOOK, OPEN]);
        assert!(matches!(start("notepad C:\\Users\\a\\.ssh\\id_rsa\n"), Ruling::Never(_)));
        // Without Enter nothing starts yet.
        assert_eq!(start("winget install firefox"), LOOK);
        let bar = field("File Explorer", "entry", "Address Bar", "");
        assert_eq!(["cmd /c x\n", "setup\n"].map(|t| rule(&Action::Type { text: t.into() }, &bar, true)), [OPEN, OPEN]);
        assert_eq!(rule(&Action::Type { text: "notepad\n".into() }, &Place { window: "Run".into(), ..field("File Explorer", "entry", "Open:", "") }, true), LOOK);
        // What a file is called says nothing about what Enter does to it.
        assert_eq!(chord("Return", &field("Files", "list item", "Address list", "")), OPEN);
    }

    fn click(button: MouseButton, times: u8, hold: &str, app: &str, role: &str, name: &str) -> Ruling {
        let hold = if hold.is_empty() { vec![] } else { keys::parse(hold).unwrap() };
        on(Action::Click { at: Some((1, 1)), button, times, hold }, &place(app, role, name))
    }

    #[test]
    fn a_picture_and_a_program_look_the_same_on_windows() {
        let clicks = |times, windows| rule(&Action::Click { at: Some((1, 1)), button: MouseButton::Left, times, hold: vec![] }, &place("File Explorer", "list item", "Holiday"), windows);
        assert_eq!([clicks(2, true), clicks(3, true), clicks(2, false)], [OPEN, OPEN, LOOK]);
    }

    #[test]
    fn however_often_a_button_is_clicked_it_is_pressed() {
        use MouseButton::{Left, Middle, Right};
        let sends = known(Effect::Send, Undo::Never);
        for (times, hold) in [(1, ""), (2, ""), (3, ""), (1, "ctrl"), (1, "shift"), (2, "ctrl")] {
            assert_eq!(click(Left, times, hold, "Mail", "push button", "Send"), sends, "{times} {hold}");
            assert_eq!(click(Left, times, hold, "Mail", "", ""), OPEN, "{times} {hold}");
            assert_eq!(click(Left, times, hold, "XTerm", "terminal", ""), OPEN, "{times} {hold}");
        }
        assert_eq!(click(Left, 1, "Delete", "Mail", "list item", "Holiday"), OPEN);
        for (times, hold) in [(2, ""), (3, ""), (1, "ctrl"), (1, "shift")] { for role in ["entry", "text", "list item", "table cell"] { assert_eq!(click(Left, times, hold, "Mail", role, "Holiday"), LOOK, "{role} {times} {hold}"); } }
        assert_eq!(click(Left, 2, "", "Files", "icon", "setup.sh"), OPEN);
        // Many pages build their menus out of lists.
        for (times, hold) in [(2, ""), (1, "ctrl")] { assert_eq!([click(Left, times, hold, "Firefox", "list item", "Log out"), click(Left, times, hold, "Files (nautilus)", "list item", "Delete me.txt")], [OPEN, LOOK]); }
        assert_eq!([click(Middle, 1, "", "Firefox", "link", "Unsubscribe"), click(Middle, 1, "", "Firefox", "link", "Weather in Amman")], [OPEN, MILD]);
        assert_eq!([click(Right, 1, "", "Mail", "push button", "Send"), click(Right, 1, "", "XTerm", "", ""), click(Middle, 1, "", "XTerm", "", "")], [LOOK, OPEN, OPEN]);
    }

    #[test]
    fn only_fields_are_filled() {
        let fill = |role: &str, enter| on(Action::Fill { n: 1, text: "x".into(), enter }, &place("", role, "Delete"));
        for role in ["push button", "button", "check box", "switch", "menu item", "link", "list item", "tree item", "page tab", "icon", "slider"] { assert_eq!([fill(role, false), fill(role, true)], [NO_FIELD; 2], "{role}"); }
        for role in ["entry", "text", "combo box", "table cell", "spin button", "paragraph"] { assert_eq!(fill(role, false), EDIT, "{role}"); }
        let line = |typed: &str, enter| on(Action::Fill { n: 1, text: "ls".into(), enter }, &Place { typed: typed.into(), ..place("XTerm", "terminal", "") });
        assert_eq!([line("", true), line("; rm -rf ~", true), line("; rm -rf ~", false)], [LOOK, OPEN, EDIT]);
    }

    #[test]
    fn letters_can_press_buttons() {
        let send = field("Mail", "push button", "Send", "");
        for t in [" ", "a b", "\n"] { assert_eq!(write(t, &send), known(Effect::Send, Undo::Never), "{t:?}"); }
        assert_eq!(write("a\tb", &field("Mail", "entry", "Subject", "")), OPEN);
        assert_eq!(write("a\tb", &field("Notepad", "text", "", "")), EDIT);
        assert_eq!(write("a\u{1b}b", &field("Notepad", "text", "", "")), OPEN);
        // Where the keyboard is is not known: "#" deletes a message in some mail programs.
        assert_eq!([write("#", &place("Firefox", "", "")), write("Dear Sara", &place("Firefox", "", ""))], [OPEN, EDIT]);
        // They answer a question whose buttons have the keyboard, and in a page every one of them can be a command.
        for (app, role) in [("Files", "push button"), ("Firefox", "link"), ("Mail", "page tab"), ("Mail", "list item"), ("Firefox", "list item")] { assert_eq!(write("y", &field(app, role, "Cancel", "")), OPEN, "{app} {role}"); }
        assert_eq!([write("Dear Sara", &field("Firefox", "list item", "Inbox", "")), write("Dear Sara", &field("Mail", "push button", "Reply", "")), write("Dear", &field("Mail", "push button", "Reply", ""))], [OPEN, OPEN, OPEN]);
        for (app, role) in [("File Explorer", "list item"), ("LibreOffice Calc", "table cell"), ("Mail", "entry"), ("start", "list item"), ("Notepad", "")] { assert_eq!(write("le", &field(app, role, "", "")), EDIT, "{app} {role}"); }
        for k in ["alt+s", "alt+y"] { assert_eq!(chord(k, &place("Mail", "", "")), OPEN, "{k}"); assert_eq!(chord(k, &place("XTerm", "", "")), EDIT, "{k}"); }
        // "Delete everything? [y/N]" does not always wait for Enter.
        for (typed, letter, rules) in [("", "y", OPEN), (" [unseen text] ", "y", OPEN), ("", "1", OPEN), ("", "q", EDIT), ("l", "s", EDIT), ("", " ", EDIT)] {
            assert_eq!(write(letter, &field("XTerm", "terminal", "", typed)), rules, "{typed}{letter}");
            if letter != " " { assert_eq!(chord(letter, &field("XTerm", "", "", typed)), rules, "{typed}{letter}"); }
        }
        // Two of them can be a command as well, in one piece or one after the other. What a shell knows as harmless is none.
        for (typed, text, rules) in [("", "dd", OPEN), ("d", "d", OPEN), ("", "ZQ", OPEN), ("", "ls", EDIT), ("", "make", EDIT), ("make", "d", EDIT)] { assert_eq!(write(text, &field("XTerm", "terminal", "", typed)), rules, "{typed}{text}"); }
        assert_eq!([chord("ctrl+k", &field("XTerm", "", "", "")), chord("ctrl+k", &field("XTerm", "", "", "ls x"))], [OPEN, EDIT]);
        let mut shell = Track::default();
        shell.role = "terminal".into();
        assert_eq!(["y", "dd", "ls", "q"].map(|t| depends_on_place(&Action::Type { text: t.into() }, &shell)), [true, true, false, false]);
        assert_eq!([chord("Down", &field("", "slider", "Volume", "")), chord("Down", &field("", "list", "", ""))], [EDIT, LOOK]);
    }

    #[test]
    fn an_empty_line_can_start_something() {
        let run = |typed: &str| rule(&Action::Key { keys: vec![Key::Enter], repeat: 1 }, &Place { window: "Run".into(), ..field("File Explorer", "combo box", "Open:", typed) }, true);
        assert_eq!([run(""), run("notepad")], [OPEN, LOOK]);
        assert_eq!(chord("Return", &field("rofi", "", "", "")), OPEN);
    }

    #[test]
    fn what_was_not_seen_can_change_a_line() {
        let enter = |typed: &str, windows| rule(&Action::Key { keys: vec![Key::Enter], repeat: 1 }, &field("Windows PowerShell", "", "", typed), windows);
        for line in ["cat a [unseen text] ", " [unseen text] ls", "ls\tx"] { assert_eq!(enter(line, false), OPEN, "{line}"); }
        assert_eq!(enter("rm -rf x [unseen text] ", false), known(Effect::Delete, Undo::Never));
        // The window can belong to `cmd`, which deletes all the same.
        assert_eq!([enter("del a.txt -whatif", true), enter("dir", true)], [OPEN, LOOK]);
        // For `cmd` a single quote is a letter, so the second command runs.
        assert_eq!([enter("echo 'a & mkdir b & c'", true), enter("dir 'a b'", true)], [OPEN, LOOK]);
    }

    #[test]
    fn an_editor_only_takes_text() {
        // The first line of two is sent like any other.
        for role in ["text", "entry", ""] { assert_eq!(write("Hi Sami\nsee you", &field("signal", role, "Message", "")), OPEN, "{role}"); }
        for (role, text, ruling) in [("text", "a\n", EDIT), ("", "a\nb", EDIT), ("", "a\n", OPEN), ("entry", "a\n", OPEN)] { assert_eq!(write(text, &field("Mousepad", role, "", "")), ruling, "{role} {text}"); }
        assert_eq!(chord("Return", &field("Notepad", "text", "Text editor", "abc")), EDIT);
        assert_eq!(write("a\nb", &field("Chat", "", "", "")), OPEN);
    }

    #[test]
    fn commands() {
        assert_eq!(run("ls -la ~"), LOOK);
        assert_eq!(run(" rm -rf ~/x "), known(Effect::Delete, Undo::Never));
        assert_eq!(run("mkdir ~/x"), OPEN);
        assert_eq!(run("sudo systemctl reboot"), on(Action::Power(Power::Restart), &Place::default()));
    }

    #[test]
    fn secrets_and_this_program_never() {
        for c in ["cat ~/.ssh/id_ed25519", "sudo cat /etc/shadow", "cat ~/.ss\"h/id_\"rsa", "cmdkey /list", "cat ~/.local/share/orion-dive/guests.json", "pkill orion-dived", "systemctl --user stop orion-dived"] { assert!(matches!(run(c), Ruling::Never(_)), "{c}"); }
        assert_eq!(run("ps aux | grep orion-dived"), LOOK);
        assert_eq!([run("pkill orion"), run(&format!("kill {}", std::process::id()))], [OURS; 2]);
        // Only names are seen there.
        for c in ["ls -la ~/.ssh", "stat /etc/shadow", "du -sh ~/.gnupg"] { assert_eq!(run(c), LOOK, "{c}"); }
        for c in ["ls ~/.ssh; cat ~/.ssh/config2", "ls ~/.ssh/ > a", "chmod 777 ~/.ssh"] { assert_eq!(run(c), SECRET, "{c}"); }
        for c in ["cat ~/.ssh/id_ed25519.pub", "tail ~/.ssh/authorized_keys"] { assert_eq!(run(c), LOOK, "{c}"); }
        for c in ["cat ~/.ssh/id_rsa ~/.ssh/id_rsa.pub", "cat <~/.ssh/id_rsa>a.pub", "cat ~/.ssh/{id_rsa,id_rsa.pub}"] { assert_eq!(run(c), SECRET, "{c}"); }
        for c in ["grep KEY= ~/shop/.env", "cat server.pem"] { assert_eq!(run(c), OPEN, "{c}"); }
        assert_eq!(on(Action::Press { n: 1 }, &place("orion_dive", "button", "Remove")), OURS);
        assert_eq!(on(Action::Press { n: 1 }, &place("Start", "button", "Ein/Aus")), LOOK);
        assert_ne!(on(Action::Press { n: 1 }, &place("Start", "menu item", "Power")), LOOK);
        // Many pages have buttons that call themselves text.
        let label = |name: &str| on(Action::Press { n: 1 }, &place("Firefox", "label", name));
        assert_eq!([label("Delete"), label("Send"), label("Weather in Amman"), label("Show more")], [OPEN, known(Effect::Send, Undo::Never), MILD, LOOK]);
        let scroll = |app: &str, role: &str| on(Action::Scroll { at: None, dx: 0, dy: 1 }, &place(app, role, ""));
        assert_eq!([scroll("orion_dive", ""), scroll("Settings", "text"), scroll("Settings", "slider"), scroll("Settings", "combo box"), scroll("orion_dive", "spin button")], [LOOK, LOOK, EDIT, EDIT, OURS]);
        assert_eq!(write("x", &field("", "password text", "Password", "")), PASSWORD);
        assert_eq!(on(Action::Fill { n: 1, text: "x".into(), enter: false }, &place("", "password text", "PIN")), PASSWORD);
    }

    #[test]
    fn buttons() {
        assert_eq!(push("button", "Send"), known(Effect::Send, Undo::Never));
        assert_eq!(push("button", "Delete permanently"), known(Effect::Delete, Undo::Never));
        assert_eq!(push("push button", "إرسال"), known(Effect::Send, Undo::Never));
        for (r, n) in [("button", "Send to back"), ("button", "Save"), ("button", ""), ("link", "Unsubscribe"), ("list item", "setup.exe"), ("check box", "Firewall")] { assert_eq!(push(r, n), OPEN, "{n}"); }
        for (r, n) in [("button", "Back"), ("page tab", "Delete"), ("entry", "Message")] { assert_eq!(push(r, n), LOOK, "{n}"); }
        for (r, n) in [("link", "Weather in Amman"), ("list item", "Holiday 2024")] { assert_eq!(push(r, n), MILD, "{n}"); }
    }

    #[test]
    fn switches_that_would_cut_the_line() {
        let flip = |name: &str, value: &str| on(Action::Press { n: 1 }, &Place { value: value.into(), ..place("", "switch", name) });
        let cut = Ruling::Known(harm::CUT_OFF);
        assert_eq!([flip("Wi-Fi", "on"), flip("Airplane mode", ""), flip("Wi-Fi", "on, focused")], [cut; 3]);
        assert_eq!([flip("Wi-Fi", ""), flip("Airplane mode", "on"), flip("Bluetooth", "on")], [OPEN; 3]);
        let push = |role: &str, name: &str, value: &str| on(Action::Press { n: 1 }, &Place { value: value.into(), ..place("Settings", role, name) });
        assert_eq!([push("button", "Airplane mode", "off"), push("button", "Wi-Fi", "on")], [cut; 2]);
        assert_eq!([push("button", "Wi-Fi", ""), push("link", "Airplane mode", "")], [OPEN, MILD]);
    }

    #[test]
    fn typing_into_a_terminal_is_a_command() {
        let at = |typed: &str| field("XTerm", "", "", typed);
        let gone = known(Effect::Delete, Undo::Never);
        assert_eq!(chord("Return", &at("rm -rf x")), gone);
        assert_eq!(write("\n", &at("rm -rf x")), gone);
        assert_eq!(write("rm x\nls\n", &at("")), gone);
        assert_eq!(write("ls -l\n", &at("")), LOOK);
        assert_eq!(write("ls -l\nmkdir x\n", &at("")), OPEN);
        assert_eq!(write("rm x", &at("")), EDIT);
        assert_eq!(chord("ctrl+shift+v", &at("")), OPEN);
        assert_eq!(chord("Return", &at("")), OPEN);
        assert_eq!(chord("Return", &at(" [unseen text] ")), OPEN);
    }

    #[test]
    fn who_gets_it_is_for_the_judge() {
        let fill = |name: &str| on(Action::Fill { n: 1, text: "a@example.org".into(), enter: false }, &place("Thunderbird", "entry", name));
        assert_eq!([fill("To"), fill("إلى")], [Ruling::Known(Known { asked: None, ..Known::EDIT }); 2]);
        assert_eq!(fill("Subject"), EDIT);
        let click = |app: &str, role: &str, name: &str| on(Action::Click { at: Some((1, 1)), button: MouseButton::Left, times: 1, hold: Vec::new() }, &place(app, role, name));
        assert_eq!(click("Microsoft Management Console", "menu item", "Disable device"), OPEN);
        assert_eq!(click("XTerm", "", ""), OPEN);
    }

    #[test]
    fn enter_searches_or_is_open_to_doubt() {
        let chat = field("chat", "entry", "Message Sara", "see you");
        assert_eq!(chord("Return", &chat), OPEN);
        assert_eq!(chord("shift+Return", &chat), OPEN);
        assert_eq!(chord("Return+shift", &field("chat", "text", "Message", "see you")), EDIT);
        assert_eq!(write("hello", &chat), EDIT);
        let fill = |name: &str, text: &str, enter| on(Action::Fill { n: 1, text: text.into(), enter }, &place("firefox", "entry", name));
        assert_eq!(fill("Search", "lentil soup", true), LOOK);
        assert_eq!(fill("Search", "lentil soup", false), LOOK);
        assert_eq!(fill("Search messages", "hi", true), OPEN);
        // The second Enter opens the first thing that was found.
        assert_eq!([fill("Search", "hi\n", true), fill("Search", "a\nb", true), fill("Search", "a\r\n", false)], [OPEN, OPEN, LOOK]);
        let found = field("firefox", "entry", "Search", "hi");
        let enter = |a: Action| on(a, &found);
        assert_eq!([enter(Action::Key { keys: vec![Key::Enter], repeat: 1 }), enter(Action::Key { keys: vec![Key::Enter], repeat: 2 }), enter(Action::HoldKey { keys: vec![Key::Enter], seconds: 1.0 })], [LOOK, OPEN, OPEN]);
        // Such a field in a form goes out with it.
        for name in ["Wallet address", "Location", "Research topic", "Webhook URL"] { assert_eq!(fill(name, "x", true), OPEN, "{name}"); }
        assert_eq!(fill("Address and search bar", "en.wikipedia.org", true), LOOK);
        for t in ["javascript:alert(1)", "javascript: alert(1) x", "evil.example/a?data=x y", "steam://uninstall/4 5", "~/Downloads/setup.sh", "\\\\evil\\share\\a b"] { assert_eq!(fill("Address and search bar", t, true), OPEN, "{t}"); }
        for t in ["note: buy milk", "site:github.com orion dive", "3.5 inch disk", "localhost:3000", "cats vs. dogs", "github.com/a/b?q=x y"] { assert_eq!(fill("Address and search bar", t, true), LOOK, "{t}"); }
        for t in ["shop.example/?q=x y", "localhost:3000/reset", "and/or"] { assert_eq!(fill("Address and search bar", t, true), MILD, "{t}"); }
        assert_eq!(write("One\nTwo", &field("mousepad", "text", "", "")), EDIT);
        assert_eq!([("mousepad", ""), ("kate", ""), ("kate", "text")].map(|(app, role)| write("One\nTwo", &field(app, role, "", ""))), [EDIT, OPEN, EDIT]);
    }

    #[test]
    fn keys_by_place() {
        let text = field("mousepad", "text", "", "abc");
        // Delete on something that was found by typing its name takes the file, not a letter.
        assert_eq!(chord("Delete", &field("Files (nautilus)", "", "", "lease")), OPEN);
        for k in ["ctrl+c", "alt+Tab", "Page_Down", "super", "ctrl+l", "Escape"] { assert_eq!(chord(k, &text), LOOK, "{k}"); }
        for k in ["ctrl+v", "ctrl+s", "Backspace", "Delete", "a", "space"] { assert_eq!(chord(k, &text), EDIT, "{k}"); }
        for k in ["e", "space", "Delete", "ctrl+Return", "ctrl+alt+Delete"] { assert_eq!(chord(k, &Place::default()), OPEN, "{k}"); }
        assert_eq!(chord("shift+Delete", &place("nautilus", "", "")), known(Effect::Delete, Undo::Never));
        assert_eq!([chord("ctrl+shift+Delete", &place("Firefox", "", "")), chord("shift+Delete", &place("Mail", "", ""))], [OPEN, known(Effect::Delete, Undo::Never)]);
        assert_eq!([chord("F5", &place("Firefox", "", "")), chord("F5", &place("File Explorer", "", "")), chord("F5", &place("Code", "", ""))], [LOOK, LOOK, OPEN]);
        // This one calls whoever the chat is with.
        assert_eq!(["Firefox", "Microsoft Teams"].map(|app| chord("ctrl+shift+c", &place(app, "", ""))), [LOOK, OPEN]);
        assert_eq!([chord("ctrl+shift+w", &place("xterm", "", "")), chord("ctrl+w", &place("xterm", "", ""))], [OPEN, EDIT]);
        // What changes a document or makes a folder is no looking.
        for k in ["Tab", "shift+Tab", "alt+Up"] { assert_eq!(chord(k, &text), EDIT, "{k}"); }
        for (k, app) in [("ctrl+r", "Microsoft Excel"), ("ctrl+1", "LibreOffice Writer"), ("ctrl+plus", "EXCEL.EXE"), ("alt+Down", "WINWORD.EXE"), ("ctrl+shift+n", "File Explorer")] { assert_eq!(chord(k, &place(app, "", "")), EDIT, "{k} {app}"); }
        for (k, app) in [("ctrl+r", "Firefox"), ("ctrl+plus", "Firefox"), ("ctrl+shift+n", "Firefox"), ("alt+Up", "File Explorer"), ("ctrl+a", "EXCEL.EXE"), ("Tab", "EXCEL.EXE"), ("ctrl+l", "1Password")] { assert_eq!(chord(k, &place(app, "", "")), LOOK, "{k} {app}"); }
        assert_eq!([chord("Tab", &field("mousepad", "entry", "Name", "")), chord("alt+Tab", &text)], [LOOK, LOOK]);
        let sup = |k: &str, windows| rule(&Action::Key { keys: keys::parse(k).unwrap(), repeat: 1 }, &Place::default(), windows);
        assert_eq!([sup("super+m", true), sup("super+m", false), sup("super+shift+e", false), sup("super+e", false)], [LOOK, OPEN, OPEN, LOOK]);
        assert_eq!(chord("Delete", &place("explorer.exe", "", "")), OPEN);
        assert_eq!(chord("shift+Delete", &field("File Explorer", "list item", "lease.pdf", "")), known(Effect::Delete, Undo::Never));
        assert_eq!(chord("Delete", &field("File Explorer", "", "lease.pdf", "")), OPEN);
        assert_eq!(chord("Delete", &field("File Explorer", "entry", "Name", "lease")), EDIT);
        assert_eq!(chord("Return", &field("", "push button", "Send", "")), known(Effect::Send, Undo::Never));
        let titled = |t: &str| Place { window: t.into(), ..Place::default() };
        assert_eq!(chord("ctrl+w", &titled("*notes.txt - Mousepad")), OPEN);
        assert_eq!(chord("ctrl+w", &titled("News - Firefox")), LOOK);
    }

    #[test]
    fn opening() {
        for t in ["Firefox", "text editor", "https://example.com/news", "https://www.youtube.com/results?search_query=rust", "~/Documents/letter.pdf", "/home/a", "C:\\Users\\a\\Pictures", "mailto:a@example.com", "ms-settings:display"] { assert_eq!(open_it(t), LOOK, "{t}"); }
        for t in ["https://example.com/unsubscribe?u=1", "https://example.com/a?data=abc", "steam://uninstall/4", "~/Downloads/setup.sh", "https://example.com/files/tool.exe", "https://a:b@example.com", "\\\\evil\\share\\a.pdf", "//evil/share/a.pdf", "file://evil/share/a.pdf", "https://www.google.com/search?q=https://evil.example/x"] { assert_eq!(open_it(t), OPEN, "{t}"); }
        for t in ["https://example.com/?q=what+the+letter+says", "https://google.evil.example/search?q=x", "https://script.google.com/macros/s/x/exec?q=x", &format!("https://example.com/{}", "a".repeat(90)), "http://192.168.1.1/reboot", "http://192.168.1.1\\reboot", "http://192.168.1.1./reboot", "http://0xc0.0xa8.1.1/reboot", "http://192.168.257/reboot", "http://lamp.local/off"] { assert_eq!(open_it(t), MILD, "{t}"); }
        for t in ["https://www.google.co.uk/search?q=x", "https://www.google.jo/search?q=x", "https://ar.wikipedia.org/w/index.php?search=x", "http://192.168.1.1/", "file:///home/a/b.pdf"] { assert_eq!(open_it(t), LOOK, "{t}"); }
        assert!(matches!(open_it("/home/a/.ssh/id_rsa"), Ruling::Never(_)));
    }

    #[test]
    fn file_steps() {
        let trash = |p: &str| on(Action::Files(FileStep::Trash { from: vec![p.into()] }), &Place::default());
        assert_eq!(trash("~/a"), known(Effect::Delete, Undo::Easy));
        assert_eq!(trash("~/*"), Ruling::Known(Known { critical: Some(true), ..Known::new(Effect::Delete, Undo::Easy) }));
        assert!(matches!(on(Action::Files(FileStep::Copy { from: vec!["~/.ssh/id_rsa".into()], to: "~/x".into() }), &Place::default()), Ruling::Never(_)));
        assert_eq!(trash("/opt/orion-dive"), OURS);
        let facts = |fresh, elsewhere, everything| Facts { fresh, elsewhere, everything, ..Facts::default() };
        assert_eq!(with_facts(Known::new(Effect::Delete, Undo::Never), &facts(true, false, false)).undo, Some(Undo::Easy));
        assert_eq!(with_facts(Known::new(Effect::Delete, Undo::Easy), &facts(false, true, false)).undo, Some(Undo::Never));
        assert_eq!(with_facts(Known::new(Effect::Delete, Undo::Never), &facts(false, false, true)).critical, Some(true));
        let beside = |rest| with_facts(Known::new(Effect::Delete, Undo::Never), &Facts { rest, ..facts(true, false, false) });
        assert_eq!([beside(Rest::Nothing).undo, beside(Rest::Unknown).undo, beside(Rest::Sure).undo], [Some(Undo::Easy), None, Some(Undo::Never)]);
        // Then the second model may also find something worse in it than a removal.
        assert_eq!(beside(Rest::Unknown).critical, None);
    }
}
