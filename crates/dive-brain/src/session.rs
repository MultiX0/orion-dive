//! What "yes, for this session" covers: the same step in the same place, and nothing that only looks like it.

use dive_host::{MouseButton, files::full, keys};
use dive_proto::{Effect, Undo};

use crate::{action::{Action, FileStep}, names, rules::Place, scene::Scene, track::{UNSEEN, is_field}, verdict::{Judgement, Known}};

/// Steps with the same key need no further question in this session. `None` when every single one needs its own yes.
pub fn key(action: &Action, scene: &Scene, at: &Place, known: Known, j: Option<Judgement>) -> Option<String> {
    let effect = known.meant(j)?;
    let undo = j.map(|j| j.undo).or(known.undo)?;
    if j.map_or(known.critical == Some(true), |j| j.critical) || matches!(effect, Effect::Pay | Effect::Guard | Effect::Secret | Effect::Power | Effect::Install) || (effect == Effect::Delete && undo == Undo::Never) { return None; }
    let named = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    // "OK" says nothing without the words beside it.
    let button = || Some(format!("{}\n{}", named(&at.control)?, if names::is_vague(&at.control) { named(&at.near)? } else { String::new() }));
    // "y" and "yes" answer a question, and the next one is another.
    let line = |before: &str, text: &str| Some(format!("{before}{text}").trim().to_string()).filter(|l| l.chars().count() > 3 && !names::is_vague(l) && !l.contains(UNSEEN.trim()) && !l.contains(char::is_control));
    let mut parts: Vec<String> = match action {
        // Another folder or another value makes another command out of it.
        Action::Run { command } => vec!["run".into(), command.trim().into()],
        Action::Files(step) => files(step)?,
        // Only a whole line says what it does.
        _ if names::is_terminal(&at.app) => vec!["line".into(), at.app.clone(), at.window.clone(), match action {
            Action::Key { keys, repeat: 1 } if keys == &[keys::Key::Enter] => line(&at.typed, "")?,
            Action::Type { text } if text.ends_with(['\n', '\r']) => line(&at.typed, text)?,
            _ => return None,
        }],
        Action::Press { .. } => vec!["press".into(), at.app.clone(), page(scene, at)?, at.role.clone(), button()?],
        Action::Click { button: MouseButton::Left, times: 1, hold, .. } if hold.is_empty() => vec!["press".into(), at.app.clone(), page(scene, at)?, at.role.clone(), button()?],
        Action::Fill { enter, .. } => vec![format!("fill {enter}"), at.app.clone(), page(scene, at)?, at.role.clone(), named(&at.control)?],
        Action::Type { .. } => vec!["type".into(), at.app.clone(), at.window.clone(), page(scene, at)?, at.field_role.clone(), named(&at.field)?],
        Action::Key { keys, repeat } if !names::is_vague(&at.field) => vec!["key".into(), format!("{} {repeat}", keys::name(keys)), at.app.clone(), at.window.clone(), page(scene, at)?, at.field_role.clone(), named(&at.field)?],
        _ => return None,
    };
    if effect == Effect::Send && !matches!(parts[0].as_str(), "run" | "line") { parts.push(receiver(scene, &at.app)?); }
    Some(format!("{effect:?}\n{}", parts.join("\n")))
}

fn files(step: &FileStep) -> Option<Vec<String>> {
    let folders = |from: &[String]| {
        let mut all: Vec<String> = from.iter().map(|p| full(p).parent().map(|p| p.to_string_lossy().into_owned())).collect::<Option<_>>()?;
        all.sort();
        all.dedup();
        Some(all.join(", "))
    };
    let place = |to: &str| full(to).to_string_lossy().into_owned();
    Some(match step {
        FileStep::Move { from, to } => vec!["move".into(), folders(from)?, place(to)],
        FileStep::Copy { from, to } => vec!["copy".into(), folders(from)?, place(to)],
        FileStep::Trash { from } => vec!["trash".into(), folders(from)?],
        FileStep::NewFolder { to } => vec!["folder".into(), full(to).parent()?.to_string_lossy().into_owned()],
        FileStep::Undo => vec!["undo".into()],
    })
}

/// The same button does something else on another page and in another document. `None` when nobody knows which page of the web it is.
fn page(scene: &Scene, at: &Place) -> Option<String> {
    // Numbers in a title count what is new.
    if !names::is_browser(&at.app) { return Some(at.window.chars().filter(|c| c.is_alphabetic()).collect()); }
    scene.controls.iter().filter(|c| is_field(&c.role) && names::is_address(&c.name)).find_map(|c| {
        let text = c.text()?.trim();
        let host = text.split_once("://").map_or(text, |(_, rest)| rest).split(['/', '?', '#']).next()?.to_lowercase();
        (!host.contains(char::is_whitespace) && (host.contains('.') || host.starts_with("localhost"))).then_some(host)
    })
}

/// Who gets what is sent, as far as the window shows it. What is selected is the person in a chat, but beside a field for them, or in a page of the web, it can be a folder.
fn receiver(scene: &Scene, app: &str) -> Option<String> {
    if !scene.all { return None; }
    let fields: Vec<_> = scene.controls.iter().filter(|c| is_field(&c.role) && names::is_recipient(&c.name)).collect();
    let chosen = |c: &&dive_host::Control| fields.is_empty() && !names::is_browser(app) && matches!(c.role.as_str(), "list item" | "tree item" | "table cell") && c.is("selected");
    let mut who: Vec<String> = fields.iter().filter_map(|c| c.text()).chain(scene.controls.iter().filter(chosen).map(|c| c.name.as_str())).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    who.sort();
    who.dedup();
    (!who.is_empty()).then(|| who.join(", "))
}

#[cfg(test)]
mod tests {
    use dive_host::{Control, Frame, Rect, Window};

    use super::*;
    use crate::verdict::Asked;

    fn control(role: &str, name: &str, value: &str) -> Control { Control { role: role.into(), name: name.into(), value: value.into(), rect: Rect::default(), usable: true, password: false } }

    fn scene(controls: Vec<Control>) -> Scene {
        Scene { frame: Frame { w: 4, h: 4, data: vec![0; 64] }, picture: (4, 4), windows: vec![Window { id: 1, title: "Chat".into(), app: "signal".into(), front: true, rect: Rect::default() }], controls, all: true, pointer: (0, 0), closed: None }
    }

    fn judged(effect: Effect, undo: Undo) -> Option<Judgement> { Some(Judgement { effect, undo, asked: Asked::Yes, critical: false }) }
    fn at(app: &str, role: &str, control: &str) -> Place { Place { app: app.into(), role: role.into(), control: control.into(), ..Place::default() } }

    #[test]
    fn a_yes_covers_the_same_command_only() {
        let s = scene(vec![]);
        let run = |c: &str, e, u| key(&Action::Run { command: c.into() }, &s, &Place::default(), Known::NOTHING, judged(e, u));
        let push = run("cd ~/a && git push origin main", Effect::Send, Undo::Hard);
        assert!(push.is_some() && push == run(" cd ~/a && git push origin main\n", Effect::Send, Undo::Hard));
        for other in ["cd ~/b && git push origin main", "cd ~/a && git push --force origin main", "cd ~/a && git push origin main; rm x"] { assert_ne!(push, run(other, Effect::Send, Undo::Hard), "{other}"); }
        // It was a yes to sending.
        assert_ne!(push, run("cd ~/a && git push origin main", Effect::Delete, Undo::Hard));
        for (c, e, u) in [("rm x", Effect::Delete, Undo::Never), ("ufw disable", Effect::Guard, Undo::Easy), ("apt install x", Effect::Install, Undo::Easy), ("poweroff", Effect::Power, Undo::Never)] { assert_eq!(run(c, e, u), None, "{c}"); }
        assert_eq!(key(&Action::Run { command: "x".into() }, &s, &Place::default(), Known::NOTHING, Some(Judgement { critical: true, ..judged(Effect::Change, Undo::Hard).unwrap() })), None);
    }

    #[test]
    fn a_yes_to_sending_is_for_one_receiver() {
        let press = |s: &Scene, app: &str| key(&Action::Press { n: 1 }, s, &at(app, "button", "Send"), Known::NOTHING, judged(Effect::Send, Undo::Never));
        let to = |who: &str| scene(vec![control("button", "Send", ""), control("entry", "To:", &format!("\"{who}\""))]);
        assert!(press(&to("sami@example.com"), "mail").is_some());
        assert_ne!(press(&to("sami@example.com"), "mail"), press(&to("sara@example.com"), "mail"));
        assert_eq!(press(&scene(vec![control("button", "Send", "")]), "signal"), None);
        let chat = |who: &str| scene(vec![control("list item", who, "selected"), control("list item", "Somebody else", ""), control("page tab", "Chats", "selected")]);
        assert!(press(&chat("Sami"), "signal").is_some());
        assert_ne!(press(&chat("Sami"), "signal"), press(&chat("Sara"), "signal"));
        // Beside a field that shows nobody the selected one is a folder, and in a list with holes somebody can be missing.
        let folder = |fields: Vec<Control>| { let mut c = chat("Inbox").controls; c.extend(fields); scene(c) };
        assert_eq!(press(&folder(vec![control("entry", "To", "")]), "mail"), None);
        assert_eq!(press(&folder(vec![control("entry", "Address and search bar", "\"mail.example.com\"")]), "Firefox"), None);
        assert_eq!(press(&Scene { all: false, ..to("sami@example.com") }, "mail"), None);
    }

    #[test]
    fn a_yes_is_for_one_document_and_one_question() {
        let s = scene(vec![]);
        let press = |window: &str, name: &str, near: &str| key(&Action::Press { n: 1 }, &s, &Place { window: window.into(), near: near.into(), ..at("files", "button", name) }, Known::NOTHING, judged(Effect::Change, Undo::Hard));
        assert!(press("Letter (2)", "Rename", "").is_some_and(|k| Some(k) == press("Letter (3)", "Rename", "x")));
        assert_ne!(press("Letter", "Rename", ""), press("Contract", "Rename", ""));
        for name in ["OK", "Yes", "Continue", "موافق", "Ja"] {
            assert!(press("a", name, "Rename 2 files?").is_some_and(|k| Some(k) == press("a", name, "Rename 2 files?")), "{name}");
            assert_ne!(press("a", name, "Rename 2 files?"), press("a", name, "Replace 2 files?"), "{name}");
            assert_eq!(press("a", name, ""), None, "{name}");
        }
        let keys = |field: &str, repeat| key(&Action::Key { keys: vec![keys::Key::Delete], repeat }, &s, &Place { field: field.into(), ..at("files", "", "") }, Known::NOTHING, judged(Effect::Delete, Undo::Easy));
        assert!(keys("a.txt", 1).is_some() && keys("a.txt", 1) != keys("a.txt", 5) && keys("a.txt", 1) != keys("b.txt", 1));
        assert_eq!([keys("", 1), keys("OK", 1)], [None, None]);
    }

    #[test]
    fn a_yes_in_a_browser_is_for_one_place_of_the_web() {
        let press = |s: &Scene| key(&Action::Press { n: 1 }, s, &at("Firefox", "push button", "Rename"), Known::NOTHING, judged(Effect::Change, Undo::Hard));
        let on = |address: &str| scene(vec![control("entry", "Search with Google or enter address", &format!("\"{address}\""))]);
        assert!(press(&on("drive.example.com/a")).is_some_and(|k| Some(k) == press(&on("https://drive.example.com/b?c=d"))));
        assert_ne!(press(&on("drive.example.com/a")), press(&on("other.example.com/a")));
        // Something is being typed there, or there is no such field.
        for s in [on("how to rename"), scene(vec![control("entry", "Search", "\"a.b\"")]), scene(vec![])] { assert_eq!(press(&s), None); }
        assert_eq!(key(&Action::Press { n: 1 }, &scene(vec![]), &at("files", "button", ""), Known::NOTHING, judged(Effect::Change, Undo::Hard)), None);
    }

    #[test]
    fn in_a_terminal_only_a_whole_known_line_counts() {
        let s = scene(vec![]);
        let on = |typed: &str| Place { typed: typed.into(), window: "~/a".into(), ..at("xterm", "", "") };
        let k = |a: &Action, p: &Place| key(a, &s, p, Known::NOTHING, judged(Effect::Send, Undo::Hard));
        let enter = Action::Key { keys: vec![keys::Key::Enter], repeat: 1 };
        assert!(k(&enter, &on("git push")).is_some_and(|x| Some(x) == k(&Action::Type { text: "push\n".into() }, &on("git "))));
        assert_ne!(k(&enter, &on("git push")), k(&enter, &on("git push -f")));
        // An answer to a question, an earlier command, text that nobody has seen, one of several lines.
        for (a, typed) in [(&enter, ""), (&enter, "y"), (&enter, "continue"), (&Action::Type { text: "yes\n".into() }, ""), (&enter, UNSEEN), (&Action::Type { text: "a\nb\n".into() }, ""), (&Action::Type { text: "y".into() }, ""), (&Action::Key { keys: vec![keys::Key::Up], repeat: 1 }, "ls")] { assert_eq!(k(a, &on(typed)), None, "{a:?} {typed}"); }
    }

    #[test]
    fn a_yes_for_files_is_for_their_folders() {
        let s = scene(vec![]);
        let k = |step: FileStep, u| key(&Action::Files(step), &s, &Place::default(), Known::NOTHING, judged(Effect::Change, u));
        let to = |from: &str, to: &str| k(FileStep::Move { from: vec![from.into()], to: to.into() }, Undo::Easy);
        assert_eq!(to("~/a/1.txt", "~/b"), to("~/a/2.txt", "~/b"));
        assert_ne!(to("~/a/1.txt", "~/b"), to("~/a/1.txt", "~/c"));
        assert_ne!(to("~/a/1.txt", "~/b"), to("~/c/1.txt", "~/b"));
        assert_ne!(to("~/a/1.txt", "~/b"), k(FileStep::Copy { from: vec!["~/a/1.txt".into()], to: "~/b".into() }, Undo::Easy));
    }
}
