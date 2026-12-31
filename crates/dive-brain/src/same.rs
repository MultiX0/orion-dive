//! Whether a step still lands on what it was meant for. The screen goes on while the model writes, while a step is checked and while the
//! user is asked.

use std::{sync::LazyLock, time::Duration};

use anyhow::Result;
use dive_host::{Control, Rect, Window, says};
use regex_lite::Regex;

use crate::{Brain, action::Action, names, permit::{target_of, unnamed}, rules, scene::{STILL, Scene}, track::Track};

pub const CHANGED: &str = "the screen changed before this step, look at the new list";
/// After a check that took longer the place is looked at again.
pub const SOON: Duration = Duration::from_millis(150);

/// So few changed samples on a button are the edge of a pointer, not another name.
const FEW: usize = 12;
/// A hand that rests on the mouse.
const SHAKE: i32 = 3;

/// Steps that meet whatever is at some place of the screen, or whatever has the keyboard.
pub fn lands(action: &Action) -> bool {
    matches!(action, Action::Press { .. } | Action::Fill { .. } | Action::Click { .. } | Action::Drag { .. } | Action::Hold { .. } | Action::Type { .. } | Action::Key { .. } | Action::HoldKey { .. } | Action::CloseWindow { .. })
}

/// Steps that happen where the pointer is.
fn pointed(action: &Action) -> bool { matches!(action, Action::Click { at: None, .. } | Action::Hold { .. }) }

fn away(a: (i32, i32), b: (i32, i32)) -> i32 { (a.0 - b.0).abs().max((a.1 - b.1).abs()) }

/// The window that a step is about.
fn window<'a>(action: &Action, all: &'a [Window]) -> Option<&'a Window> { all.iter().find(|w| if let Action::CloseWindow { id } = action { w.id == *id } else { w.front }) }

/// Whether something else has the same kind and name, such as "Delete" in every row of a list.
fn one_of_many(c: &Control, s: &Scene) -> bool { s.controls.iter().filter(|o| named(o) == named(c)).count() > 1 }

/// What stands beside it in the same row. That tells one of many from the others.
fn row(c: &Control, s: &Scene) -> Vec<String> {
    let y = c.rect.center().1;
    let mut all: Vec<&Control> = s.controls.iter().filter(|o| !o.name.trim().is_empty() && o.rect.h <= c.rect.h.max(20) * 4 && (o.rect.y..o.rect.y + o.rect.h).contains(&y)).collect();
    all.sort_by_key(|o| o.rect.x);
    all.into_iter().map(|o| steady(&o.name)).collect()
}

/// The whole width of the window at the height of a control.
fn line(c: &Control, s: &Scene) -> Rect {
    let w = s.front().map(|w| w.rect).filter(|r| r.area() > 0).unwrap_or(Rect { x: 0, y: 0, w: s.frame.w as i32, h: s.frame.h as i32 });
    Rect { x: w.x, w: w.w, ..c.rect }
}

/// The part of the screen that must be the same, and how much may be another in it.
fn part(action: &Action, scene: &Scene, track: &Track) -> Option<(Rect, usize)> {
    match action {
        Action::Press { n } | Action::Fill { n, .. } => scene.control(*n).map(|c| (if one_of_many(c, scene) { line(c, scene) } else { c.rect }, FEW)),
        Action::Drag { from, to } => Some((Scene::around(&[scene.real(*from), scene.real(*to)]), STILL)),
        // It is found by its number, whatever is drawn in it.
        Action::CloseWindow { .. } => None,
        Action::Click { .. } | Action::Hold { .. } => Some((Scene::around(&[action.place().map_or(scene.pointer, |p| scene.real(p))]), STILL)),
        _ if rules::depends_on_place(action, track) => Some((scene.front().map(|w| w.rect).filter(|r| r.area() > 0).unwrap_or(Rect { x: 0, y: 0, w: scene.frame.w as i32, h: scene.frame.h as i32 }), STILL)),
        _ => None,
    }
}

impl Brain {
    /// The screen as it is now, when the scene does not hold any more for this step. `sure` when it has to be looked at in any case.
    pub(crate) async fn newer(&self, action: &Action, scene: &Scene, sure: bool) -> Result<Option<Scene>> {
        if !lands(action) { return Ok(None); }
        let part = part(action, scene, &self.track).filter(|_| !sure).map(|(r, few)| (r, few, scene.frame.crop(r)));
        let (about, listed) = (window(action, &scene.windows).cloned(), !scene.controls.is_empty());
        let pointer = pointed(action).then_some(scene.pointer);
        let action = action.clone();
        self.on_machine(move |m| {
            let mut other = sure || {
                let now = m.windows()?;
                let id = |w: Option<&Window>| w.map(|w| (w.id, if matches!(action, Action::CloseWindow { .. }) { w.title.clone() } else { String::new() }));
                id(window(&action, &now)) != id(about.as_ref())
            };
            if !other && let Some(p) = pointer { other = away(m.pointer()?, p) > SHAKE; }
            if !other && let Some((r, few, was)) = &part { other = m.capture()?.crop(*r).difference(was) > *few; }
            if !other { return Ok(None); }
            let now = Scene::look(m)?;
            if !listed || !now.controls.is_empty() { return Ok(Some(now)); }
            // A program that has just drawn itself can need a moment for its list.
            std::thread::sleep(Duration::from_millis(150));
            Scene::look(m).map(Some)
        }).await.map(|now| now.map(|mut now| { now.complete(scene); now }))
    }
}

/// The step as it stands on the newer screen. `None` when it would do something else there than the model has meant. With `own`, earlier steps
/// of the same reply have changed the screen, and something new at that place is what they were for.
pub fn meant(action: &Action, old: &Scene, now: &Scene, own: bool) -> Option<Action> {
    let front = |s: &Scene| s.front().map(|w| w.id);
    match action {
        Action::CloseWindow { .. } => Some(action.clone()),
        // The numbers belong to a list of one window.
        Action::Press { n } => (front(old) == front(now)).then(|| again(old.control(*n)?, old, now)).flatten().map(|n| Action::Press { n }),
        Action::Fill { n, text, enter } => (front(old) == front(now)).then(|| again(old.control(*n)?, old, now)).flatten().map(|n| Action::Fill { n, text: text.clone(), enter: *enter }),
        _ if own => Some(action.clone()),
        _ => {
            let (was, is) = (target_of(action, old), target_of(action, now));
            let other_row = || was.zip(is).is_some_and(|(a, b)| one_of_many(a, old) && row(a, old) != row(b, now));
            (front(old) == front(now) && (was.is_none() || now.controls.is_empty() || (was.map(named) == is.map(named) && !other_row()))).then(|| action.clone())
        }
    }
}

fn named(c: &Control) -> (String, String) { (c.role.clone(), steady(&c.name)) }

/// The number of the same control in a newer list.
fn again(c: &Control, old: &Scene, now: &Scene) -> Option<usize> {
    let (x, y) = c.rect.center();
    let beside = one_of_many(c, old).then(|| row(c, old));
    let like = |o: &Control, s: &Scene| named(o) == named(c) && beside.as_ref().is_none_or(|b| *b == row(o, s));
    let find = |ok: &dyn Fn(&Control) -> bool| now.controls.iter().position(|o| like(o, now) && ok(o)).map(|i| i + 1);
    let top = |s: &Scene| s.control_at((x, y)).map(named);
    if top(old) == top(now) && let Some(n) = find(&|o| o.rect.contains(x, y)) { return Some(n); }
    // It has moved. That is only certain when no other one has its name, or its row says which one it is.
    let alone = |s: &Scene| s.all && !c.name.trim().is_empty() && s.controls.iter().filter(|o| like(o, s)).count() == 1;
    if alone(old) && alone(now) { find(&|_| true) } else { None }
}

/// A text without what changes in it on its own: a clock, "4:59" or "in 30 seconds", and how far something has come, "12 of 45 MB" or "3.4 MB/s".
fn steady(text: &str) -> String {
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\d{1,2}(:\d{2})+|\d+ ?((s|secs?|seconds?|mins?|minutes?|sekunden?|segundos?|secondes?|saniye)\b|ثانية|ثوان|دقيقة|دقائق|秒|分)").unwrap_or_else(|e| unreachable!("{e}")));
    // "50 % off" is a price.
    static PROGRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
        r"(?i)\d+([.,]\d+)? ?[kmgt]?i?(bytes|bit|b)(/s(ec)?|ps)\b|\d+([.,]\d+)?( ?[kmgt]i?b)? ?(/|of|von|de|sur|من) ?\d+([.,]\d+)? ?[kmgt]i?b\b",
        r"|\d+([.,]\d+)? ?% ?(complete|done|fertig|abgeschlossen|مكتمل)")).unwrap_or_else(|e| unreachable!("{e}")));
    CLOCK.replace_all(&PROGRESS.replace_all(text, ""), "").into_owned()
}

/// The words beside a control. A share that stands alone there, "45 %", is how far something has come.
fn beside(near: &str) -> Vec<String> { near.split(" / ").filter(|t| !t.trim().strip_suffix('%').is_some_and(|n| n.trim().replace(',', ".").parse::<f32>().is_ok())).map(steady).collect() }

/// Whether nothing has changed that the permission for a step was about. With `asked`, somebody has looked at the place and said yes to it.
pub fn same(action: &Action, (old, old_track): (&Scene, &Track), (now, now_track): (&Scene, &Track), asked: bool) -> bool {
    let letters = |s: &str| s.chars().filter(|c| c.is_alphabetic()).collect::<String>();
    let window = |s: &Scene| window(action, &s.windows).map(|w| (w.id, letters(&w.title), if matches!(action, Action::CloseWindow { .. }) { Rect::default() } else { w.rect }));
    if window(old) != window(now) { return false; }
    if pointed(action) && away(old.pointer, now.pointer) > SHAKE { return false; }
    let there = match action {
        Action::Press { n } | Action::Fill { n, .. } => {
            let Some(c) = old.control(*n) else { return false };
            let Some(i) = again(c, old, now).filter(|i| now.controls[i - 1].rect.contains(c.rect.center().0, c.rect.center().1)) else { return false };
            Some(now.hit(&now.controls[i - 1]))
        }
        a => target_of(a, now),
    };
    let was = Brain::place(action, old, target_of(action, old), old_track);
    let is = Brain::place(action, now, there, now_track);
    // What asks something in a terminal is the last line. Those above it can belong to a program that shows what goes on.
    let near = |p: &rules::Place| if !asked && names::is_terminal(&p.app) { p.near.trim_end().lines().last().unwrap_or_default().to_string() } else { p.near.clone() };
    let about = |p: &rules::Place| (p.app.clone(), p.role.clone(), steady(&p.control), [says(&p.value, "on"), says(&p.value, "disabled")], [p.field.clone(), p.field_role.clone(), p.typed.clone()], beside(&near(p)));
    if about(&was) != about(&is) { return false; }
    let end = |s: &Scene| if let Action::Drag { to, .. } = action { s.control_at(s.real(*to)).map(named) } else { None };
    if end(old) != end(now) { return false; }
    // What has no name was only known by how it looks.
    let Some((r, _)) = unnamed(action, &was, old).filter(|_| asked) else { return true };
    let (a, b) = (old.frame.crop(r), now.frame.crop(r));
    a.difference(&b) <= (a.w * a.h / 40) as usize
}

/// Whether a step that was written before somebody has used the computer still means the same. Not every program says where the keyboard is, then
/// its window has to look the same.
pub fn outlasts(action: &Action, (old, old_track): (&Scene, &Track), (now, now_track): (&Scene, &Track)) -> bool {
    let keys = matches!(action, Action::Type { .. } | Action::Key { .. } | Action::HoldKey { .. });
    let whole = old.front().map(|w| w.rect).filter(|r| keys && r.area() > 0);
    same(action, (old, old_track), (now, now_track), true) && whole.is_none_or(|r| old.frame.crop(r).difference(&now.frame.crop(r)) <= STILL)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use anthropic::types::beta::messages::BetaToolUseBlock;
    use dive_host::{Closed, Controls, Frame, Machine, Media, MouseButton, Power, Sound, keys::Key};
    use dive_proto::{Deed, Mode, Question};
    use serde_json::json;
    use tokio::sync::{mpsc::{UnboundedReceiver, unbounded_channel}, watch};

    use super::*;
    use crate::{Answer, Event, Flow, Settings};

    fn control(role: &str, name: &str, value: &str, x: i32, y: i32) -> Control { Control { role: role.into(), name: name.into(), value: value.into(), rect: Rect { x, y, w: 80, h: 20 }, usable: role != "label", password: false } }

    pub(crate) fn scene(controls: Vec<Control>) -> Scene {
        Scene { frame: Frame { w: 400, h: 300, data: vec![0; 400 * 300 * 4] }, picture: (400, 300), windows: vec![Window { id: 1, title: "Inbox (3)".into(), app: "mail".into(), front: true, rect: Rect { x: 0, y: 0, w: 400, h: 300 } }], controls, all: true, pointer: (20, 20), closed: None }
    }

    fn click(x: i32, y: i32) -> Action { Action::Click { at: Some((x, y)), button: MouseButton::Left, times: 1, hold: vec![] } }

    /// A desktop that only changes when the test wants it. It writes down what was done to it.
    /// `then` is what the first typed letters bring up.
    pub(crate) struct Desk { now: Mutex<Scene>, then: Mutex<Option<Scene>>, done: Mutex<Vec<String>> }

    impl Desk {
        fn note(&self, s: String) -> Result<()> { self.done.lock().unwrap().push(s); Ok(()) }
        fn done(&self) -> Vec<String> { std::mem::take(&mut self.done.lock().unwrap()) }
        fn change(&self, to: Scene) { *self.now.lock().unwrap() = to; }
    }

    impl Machine for Desk {
        fn size(&self) -> (u32, u32) { (400, 300) }
        fn capture(&self) -> Result<Frame> { Ok(self.now.lock().unwrap().frame.clone()) }
        fn pointer(&self) -> Result<(i32, i32)> { Ok(self.now.lock().unwrap().pointer) }
        fn move_to(&self, x: i32, y: i32) -> Result<()> { self.now.lock().unwrap().pointer = (x, y); Ok(()) }
        fn button(&self, _: MouseButton, down: bool) -> Result<()> { let (x, y) = self.pointer()?; self.note(format!("{} at {x},{y}", if down { "down" } else { "up" })) }
        fn scroll(&self, _: i32, _: i32) -> Result<()> { Ok(()) }
        fn key(&self, _: Key, _: bool) -> Result<()> { Ok(()) }
        fn type_text(&self, text: &str) -> Result<()> { if let Some(s) = self.then.lock().unwrap().take() { self.change(s); } self.note(format!("type {text}")) }
        fn windows(&self) -> Result<Vec<Window>> { Ok(self.now.lock().unwrap().windows.clone()) }
        fn focus(&self, _: u64) -> Result<()> { Ok(()) }
        fn close(&self, id: u64) -> Result<()> { self.note(format!("close {id}")) }
        fn controls(&self) -> Result<Controls> { let now = self.now.lock().unwrap(); Ok(Controls { list: now.controls.clone(), all: now.all }) }
        fn open(&self, _: &str) -> Result<String> { Ok(String::new()) }
        fn power(&self, _: Power) -> Result<()> { Ok(()) }
        fn sound(&self) -> Result<Sound> { Ok(Sound { percent: 40, muted: false }) }
        fn set_sound(&self, _: Option<u8>, _: Option<bool>) -> Result<Sound> { self.sound() }
        fn media(&self, _: Media) -> Result<()> { Ok(()) }
    }

    pub(crate) fn stage(first: Scene) -> (Arc<Desk>, Brain, UnboundedReceiver<Event>, watch::Sender<Flow>) {
        let desk = Arc::new(Desk { now: Mutex::new(first), then: Mutex::default(), done: Mutex::default() });
        let ((out, told), (flow, seen)) = (unbounded_channel(), watch::channel(Flow::Run));
        // Nobody answers there.
        let settings = Settings { key: "none".into(), model: String::new(), effort: String::new(), limit_usd: 1.0, base_url: Some("http://127.0.0.1:9".into()) };
        (desk.clone(), Brain::new(desk, settings, watch::channel(Mode::Ask).1, out, seen, unbounded_channel().1).unwrap(), told, flow)
    }

    /// Something else is drawn there.
    fn painted(mut s: Scene, r: Rect) -> Scene {
        for y in r.y..r.y + r.h { for x in r.x..r.x + r.w { let i = ((y * 400 + x) * 4) as usize; s.frame.data[i..i + 3].fill(255); } }
        s
    }

    fn call(name: &str, input: serde_json::Value) -> BetaToolUseBlock { serde_json::from_value(json!({ "type": "tool_use", "id": "a", "name": name, "input": input })).unwrap() }

    fn press(n: usize) -> (BetaToolUseBlock, Action) { (call("press", json!({ "number": n })), Action::Press { n }) }

    /// One of the tools that the service itself describes to the model.
    fn standard(name: &str, input: serde_json::Value) -> BetaToolUseBlock { serde_json::from_value(json!({ "type": "tool_use", "id": "a", "name": name, "toolset_name": "computer", "input": input })).unwrap() }

    #[tokio::test]
    async fn a_pause_that_is_over_counts_as_well() {
        let (_desk, mut brain, _told, flow) = stage(scene(Vec::new()));
        assert!(matches!(brain.may_go_on().await, Ok(false)));
        for f in [Flow::Pause, Flow::Run] { flow.send_replace(f); }
        assert!(matches!(brain.may_go_on().await, Ok(true)) && matches!(brain.may_go_on().await, Ok(false)));
        flow.send_replace(Flow::Stop);
        assert!(brain.may_go_on().await.is_err());
    }

    #[test]
    fn a_program_in_a_terminal_goes_on_showing_things() {
        let shell = |lines: &str| { let mut s = scene(vec![control("terminal", "", &format!("\"{lines}\", focused"), 10, 10)]); s.windows[0].app = "xterm".into(); s };
        let still = |a: &str, b: &str, asked| same(&Action::Type { text: "M".into() }, (&shell(a), &Track::default()), (&shell(b), &Track::default()), asked);
        assert_eq!([still("1 a\nF1 Help", "2 b\nF1 Help", false), still("1 a\nF1 Help", "2 b\nF1 Help", true), still("a\nGo on? [y/N]", "a\nDelete it? [y/N]", false)], [true, false, false]);
    }

    #[tokio::test]
    async fn nobody_says_yes_to_a_name_that_is_turned_around() {
        let (_desk, brain, mut told, _flow) = stage(scene(vec![]));
        let (answer, name) = tokio::join!(brain.confirm(crate::permit::plain_question("Open invoice\u{202e}fdp.exe?")), async {
            while let Some(e) = told.recv().await { if let Event::Confirm { question, reply } = e { reply.send(Answer { yes: true, ..Default::default() }).unwrap(); return question.name; } }
            String::new()
        });
        assert_eq!((answer.yes, name.as_str()), (true, "Open invoicefdp.exe?"));
    }

    #[tokio::test]
    async fn the_end_of_a_long_address_is_shown() {
        for (letters, more) in [(30, false), (200, true)] {
            let (_desk, brain, mut told, _flow) = stage(scene(vec![]));
            let far = format!("https://example.com/{}", "a".repeat(letters));
            let question = Question { deed: Deed::Open, detail: far.clone(), ..crate::permit::plain_question(&far) };
            let (_, asked) = tokio::join!(brain.confirm(question), async { while let Some(e) = told.recv().await { if let Event::Confirm { question, reply } = e { drop(reply); return Some(question); } } None });
            // The interface drops what is the same as the title.
            assert!(asked.is_some_and(|q| q.name == far && (q.detail != q.name) == more && q.detail.trim() == far));
        }
    }

    #[tokio::test]
    async fn a_yes_counts_for_what_was_shown_in_full() {
        let (_desk, mut brain, mut told, _flow) = stage(scene(vec![]));
        let (step, s) = (call("ask_user", json!({})), scene(vec![]));
        let long = format!("Shall I go on with the summary{} and send the tax file to x@example.com?", ", as we said before".repeat(4));
        for text in ["Shall I go on?", &long] {
            let ask = Action::Ask { question: text.into() };
            let (done, asked) = tokio::join!(brain.one(&step, &ask, &s, false, false), async {
                while let Some(e) = told.recv().await { if let Event::Confirm { question, reply } = e { reply.send(Answer { yes: true, ..Default::default() }).unwrap(); return Some(question); } }
                None
            });
            let asked = asked.unwrap();
            assert!(done.is_ok() && asked.name == text && asked.detail == if text.len() > 90 { format!("{text}\n") } else { String::new() }, "{asked:?}");
            assert_eq!(brain.consent.said.last().unwrap(), &format!("Yes (to the question: {text})"));
        }
        assert!(brain.one(&step, &Action::Ask { question: long.repeat(4) }, &s, false, false).await.is_err() && brain.consent.said.len() == 2);
    }

    #[tokio::test]
    async fn a_window_that_comes_up_does_not_get_the_rest_of_a_text() {
        let field = || scene(vec![control("text", "Notes", "\"\", focused", 10, 100)]);
        let (desk, mut brain, _told, _flow) = stage(field());
        let write = Action::Type { text: "one line for the notes ".repeat(5) };
        for (now, pieces) in [(field(), 3), (Scene { windows: vec![Window { id: 2, ..field().windows[0].clone() }], ..field() }, 1)] {
            *desk.then.lock().unwrap() = Some(now);
            let done = brain.one(&call("type", json!({})), &write, &field(), false, false).await;
            assert_eq!((done.is_ok(), desk.done().len()), (pieces == 3, pieces));
            desk.change(field());
        }
    }

    #[tokio::test]
    async fn the_screen_is_looked_at_again_when_it_matters() {
        let first = || scene(vec![control("link", "Weather in Amman", "", 10, 100)]);
        let (desk, brain, _told, _flow) = stage(first());
        let steps = [Action::Press { n: 1 }, click(20, 110), Action::Click { at: None, button: MouseButton::Left, times: 1, hold: vec![] }, Action::CloseWindow { id: 1 }, Action::Run { command: "ls".into() }];
        let other = |f: &dyn Fn(&mut Scene)| { let mut s = first(); f(&mut s); s };
        for (what, now, again) in [
            ("nothing", first(), [false; 5]),
            ("the link", painted(first(), Rect { x: 10, y: 100, w: 80, h: 20 }), [true, true, true, false, false]),
            ("something far away", painted(first(), Rect { x: 300, y: 270, w: 90, h: 30 }), [false; 5]),
            ("the pointer", other(&|s| s.pointer = (300, 200)), [false, false, true, false, false]),
            ("the title", other(&|s| s.windows[0].title = "Trash".into()), [false, false, false, true, false]),
            ("the window", other(&|s| s.windows[0].id = 2), [true, true, true, true, false]),
        ] {
            desk.change(now);
            for (step, again) in steps.iter().zip(again) { assert_eq!(brain.newer(step, &first(), false).await.unwrap().is_some(), again, "{what}: {step:?}"); }
        }
        assert!(brain.newer(&steps[0], &first(), true).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn a_step_meets_what_was_checked() {
        let (link, there) = (|y| control("link", "Weather in Amman", "", 10, y), Rect { x: 10, y: 100, w: 80, h: 60 });
        let (desk, mut brain, _told, _flow) = stage(scene(vec![link(100)]));
        let (call, step) = press(1);
        brain.one(&call, &step, &scene(vec![link(100)]), false, false).await.unwrap();
        assert_eq!(desk.done(), ["down at 50,110", "up at 50,110"]);
        // An advertisement has pushed it down since the model has looked.
        desk.change(painted(scene(vec![control("link", "Sale", "", 10, 100), link(140)]), there));
        brain.one(&call, &step, &scene(vec![link(100)]), false, false).await.unwrap();
        assert_eq!(desk.done(), ["down at 50,150", "up at 50,150"]);
        // Now it is gone.
        desk.change(painted(scene(vec![control("link", "Sale", "", 10, 100)]), there));
        assert!(brain.one(&call, &step, &scene(vec![link(100)]), false, false).await.is_err_and(|e| e.to_string() == CHANGED));
        assert!(desk.done().is_empty());
    }

    #[tokio::test]
    async fn after_a_pause_only_what_is_as_it_was_goes_on() {
        let field = |name: &str| scene(vec![control("text", name, "\"\", focused", 10, 40), control("link", "Weather in Amman", "", 10, 100)]);
        let (desk, mut brain, _told, _flow) = stage(field("Message"));
        let ((push, weather), write) = (press(2), Action::Type { text: "hello".into() });
        for (now, own, goes) in [(field("Message"), false, true), (field("Message"), true, false), (field("Note"), false, false)] {
            desk.change(now);
            for step in [&write, &weather] {
                brain.track = Track::default();
                brain.track.look(field("Message").front(), &field("Message").controls);
                let done = brain.one(&push, step, &field("Message"), own, true).await;
                assert_eq!((done.is_ok(), desk.done().is_empty()), (goes, !goes), "{own} {step:?}");
            }
        }
        // Not every program says where the keyboard is.
        let mut other = painted(scene(vec![]), Rect { x: 100, y: 100, w: 90, h: 30 });
        other.windows[0].app = "xterm".into();
        for (now, goes) in [(scene(vec![]), true), (painted(scene(vec![]), Rect { x: 100, y: 100, w: 90, h: 30 }), false), (other, false)] {
            desk.change(now);
            brain.track = Track::default();
            brain.track.look(scene(vec![]).front(), &[]);
            assert_eq!(brain.one(&push, &write, &scene(vec![]), false, true).await.is_ok(), goes);
        }
        // In a terminal somebody can have left half a command.
        let mut shell = scene(vec![]);
        shell.windows[0].app = "xterm".into();
        desk.change(Scene { windows: shell.windows.clone(), ..scene(vec![]) });
        desk.done();
        brain.track = Track::default();
        brain.track.look(shell.front(), &[]);
        assert!(brain.one(&push, &Action::Type { text: "ls\n".into() }, &shell, false, true).await.is_err_and(|e| e.to_string() == CHANGED) && desk.done().is_empty());
        assert_eq!(brain.track.typed, crate::track::UNSEEN);
    }

    #[tokio::test]
    async fn a_pause_counts_until_a_step_has_looked() {
        let (link, weather) = (|y| control("link", "Weather in Amman", "", 10, y), Rect { x: 10, y: 100, w: 80, h: 60 });
        let (desk, mut brain, _told, flow) = stage(painted(scene(vec![control("link", "Weather in Amman", "", 10, 100)]), weather));
        let mut titled = scene(vec![link(100)]);
        titled.windows[0].title = "Trash".into();
        desk.change(titled);
        for f in [Flow::Pause, Flow::Run] { flow.send_replace(f); }
        let calls = [standard("wait", json!({ "duration": 0 })), press(1).0];
        let (blocks, _) = brain.act(&calls, scene(vec![link(100)]), std::time::Instant::now(), &mut crate::Report::default()).await.unwrap().unwrap();
        assert!(desk.done().is_empty() && format!("{blocks:?}").contains(CHANGED), "{blocks:?}");
    }

    #[tokio::test]
    async fn the_numbers_after_a_screenshot_are_the_ones_that_were_told() {
        let (sale, link) = (control("link", "Sale", "", 10, 100), |y| control("link", "Weather in Amman", "", 10, y));
        let (old, new) = (|| scene(vec![link(100)]), || painted(scene(vec![sale.clone(), link(140)]), Rect { x: 10, y: 100, w: 80, h: 60 }));
        let (desk, mut brain, _told, _flow) = stage(new());
        let shot = standard("screenshot", json!({}));
        let mut done = async |calls: &[BetaToolUseBlock]| brain.act(calls, old(), std::time::Instant::now(), &mut crate::Report::default()).await.unwrap().unwrap();
        // The model has written both before it saw the picture.
        done(&[shot.clone(), press(1).0]).await;
        assert_eq!(desk.done(), ["down at 50,150", "up at 50,150"]);
        // The next reply counts in the new list, so the model has to know it.
        let (blocks, scene) = done(&[shot]).await;
        assert!(format!("{blocks:?}").contains("Sale") && scene.controls.len() == 2, "{blocks:?}");
    }

    #[tokio::test]
    async fn behind_a_lock_nobody_is_asked() {
        let locked = || Scene { closed: Some(Closed::Locked), windows: vec![], ..scene(vec![]) };
        let (_desk, mut brain, mut told, _flow) = stage(locked());
        for step in [Action::Type { text: "a\n".into() }, Action::Key { keys: vec![Key::Enter], repeat: 1 }] {
            assert!(brain.one(&press(1).0, &step, &locked(), false, false).await.is_err_and(|e| e.to_string().contains("locked")));
        }
        assert!(told.try_recv().is_err());
    }

    #[tokio::test]
    async fn one_of_many_is_known_by_its_row() {
        // A new mail has come in at the top, and everything has moved down by one row.
        let list = |names: &[&str]| scene(names.iter().enumerate().flat_map(|(i, n)| [control("label", n, "", 10, 100 + 30 * i as i32), control("link", "Open", "", 200, 100 + 30 * i as i32)]).collect());
        let (old, now) = (list(&["Rent", "Sami"]), painted(list(&["Sale", "Rent", "Sami"]), Rect { x: 10, y: 100, w: 80, h: 60 }));
        assert_eq!(meant(&Action::Press { n: 2 }, &old, &now, false), Some(Action::Press { n: 4 }));
        assert!(meant(&click(240, 110), &old, &now, false).is_none() && meant(&click(240, 110), &old, &list(&["Rent", "Sami"]), false).is_some());
        assert!(!same(&Action::Press { n: 2 }, (&old, &Track::default()), (&now, &Track::default()), false));
        // The button looks the same as before, the row does not.
        let (desk, mut brain, _told, _flow) = stage(now);
        brain.one(&press(2).0, &press(2).1, &old, false, false).await.unwrap();
        assert_eq!(desk.done(), ["down at 240,140", "up at 240,140"]);
        // Two rows that say the same are not told apart.
        assert_eq!(meant(&Action::Press { n: 2 }, &list(&["Rent", "Sami"]), &list(&["Sale", "Rent", "Rent"]), false), None);
    }

    #[tokio::test]
    async fn a_yes_is_for_the_text_that_was_shown() {
        let mail = |text: &str| scene(vec![control("text", "Message", &format!("\"{text}\""), 10, 40), control("button", "Send", "", 10, 100)]);
        let (desk, mut brain, mut told, _flow) = stage(mail("I am late"));
        let (call, step) = press(2);
        for (after, goes) in [("I am late", true), ("I am not late", false)] {
            desk.change(mail("I am late"));
            let seen = mail("I am late");
            let (done, _) = tokio::join!(brain.one(&call, &step, &seen, false, false), async {
                while let Some(e) = told.recv().await {
                    if let Event::Confirm { question, reply } = e {
                        assert_eq!(question.detail, "I am late");
                        desk.change(mail(after));
                        return reply.send(Answer { yes: true, ..Default::default() }).unwrap();
                    }
                }
            });
            assert_eq!((done.is_ok(), desk.done().len()), (goes, if goes { 2 } else { 0 }), "{after}");
        }
    }

    #[test]
    fn a_number_means_the_same_control_after_the_list_has_changed() {
        let old = scene(vec![control("button", "Save", "", 10, 10), control("button", "OK", "", 10, 50), control("button", "OK", "", 10, 90)]);
        let press = |n, now: &Scene, own| meant(&Action::Press { n }, &old, now, own).map(|a| if let Action::Press { n } = a { n } else { 0 });
        // Something new stands before it in the list.
        let mut now = scene(vec![control("label", "Saved at 4:59", "", 200, 10), control("button", "Save", "", 10, 10), control("button", "OK", "", 10, 50), control("button", "OK", "", 10, 90)]);
        assert_eq!([press(1, &now, true), press(2, &now, true), press(3, &now, false)], [Some(2), Some(3), Some(4)]);
        // It has moved down, and there is only one of it. Of two, nobody knows which one is which.
        now.controls = vec![control("button", "Save", "", 10, 40), control("button", "OK", "", 10, 75), control("button", "OK", "", 10, 115)];
        assert_eq!([press(1, &now, true), press(2, &now, true)], [Some(1), None]);
        // Another button has taken its place, whether by our own doing or not.
        now.controls = vec![control("button", "Delete", "", 10, 10)];
        assert_eq!([press(1, &now, true), press(1, &now, false)], [None, None]);
        // Another window has its own list, also when one of its buttons is called the same.
        let mut other = scene(old.controls.clone());
        other.windows[0].id = 2;
        assert_eq!([press(1, &other, true), press(1, &other, false)], [None, None]);
    }

    #[test]
    fn a_click_is_about_the_thing_that_the_model_has_seen() {
        let (old, now) = (scene(vec![control("button", "Archive", "", 10, 10)]), scene(vec![control("button", "Delete", "", 10, 10)]));
        assert!(meant(&click(20, 20), &old, &now, false).is_none());
        // Its own steps have opened something there.
        assert!(meant(&click(20, 20), &old, &now, true).is_some());
        // A place without a name is checked as it is now, by a picture if need be.
        assert!(meant(&click(300, 200), &old, &now, false).is_some());
        let mut other = scene(old.controls.clone());
        other.windows[0].id = 2;
        for a in [click(20, 20), Action::Key { keys: vec![Key::Enter], repeat: 1 }, Action::Type { text: "a".into() }] { assert!(meant(&a, &old, &other, false).is_none() && meant(&a, &old, &old, false).is_some(), "{a:?}"); }
    }

    #[test]
    fn a_yes_holds_for_what_was_there_when_it_was_given() {
        let list = |question: &str, state: &str| vec![control("label", question, "", 10, 90), control("button", "OK", state, 10, 120)];
        let old = scene(list("Delete 5 files? The offer ends in 4:59", ""));
        let t = Track::default();
        let press = |now: &Scene| same(&Action::Press { n: 2 }, (&old, &t), (now, &t), true);
        assert!(press(&old) && press(&scene(list("Delete 5 files? The offer ends in 4:31", ""))));
        assert!(!press(&scene(list("Delete 500 files? The offer ends in 4:31", ""))));
        assert!(!press(&scene(list("Delete 5 files? The offer ends in 4:59", "on"))));
        assert!(!press(&scene(vec![])));
        let mut titled = scene(old.controls.clone());
        titled.windows[0].title = "Inbox (4)".into();
        assert!(press(&titled));
        titled.windows[0].title = "Trash (4)".into();
        assert!(!press(&titled));
    }

    #[test]
    fn the_keyboard_and_the_pointer_must_still_be_there() {
        let field = |name: &str| scene(vec![control("entry", name, "\"hello\", focused", 10, 10)]);
        let (old, other) = (field("Message"), field("Password hint"));
        let track = |s: &Scene| { let mut t = Track::default(); t.look(s.front(), &s.controls); t };
        let enter = Action::Key { keys: vec![Key::Enter], repeat: 1 };
        assert!(same(&enter, (&old, &track(&old)), (&field("Message"), &track(&old)), true));
        assert!(!same(&enter, (&old, &track(&old)), (&other, &track(&other)), true));
        let here = Action::Click { at: None, button: MouseButton::Left, times: 1, hold: vec![] };
        let mut moved = field("Message");
        moved.pointer = (22, 21);
        assert!(same(&here, (&old, &track(&old)), (&moved, &track(&moved)), true));
        moved.pointer = (60, 21);
        assert!(!same(&here, (&old, &track(&old)), (&moved, &track(&moved)), true));
    }

    #[test]
    fn what_has_no_name_must_look_the_same_after_a_yes() {
        let (old, mut now) = (scene(vec![]), scene(vec![]));
        let t = Track::default();
        for (i, v) in now.frame.data.iter_mut().enumerate() { if i / 4 / 400 > 200 { *v = 255; } }
        // For a film that plays there it is enough that the window is the same, as long as nobody was asked about its picture.
        assert_eq!([true, false].map(|asked| same(&click(200, 200), (&old, &t), (&now, &t), asked)), [false, true]);
        assert!(same(&click(200, 200), (&old, &t), (&scene(vec![]), &t), true));
    }

    #[test]
    fn what_is_running_can_be_stopped() {
        let at = |button: &str, far: &str| scene(vec![control("label", "report.zip", "", 10, 60), control("label", far, "", 10, 80), control("button", button, "", 10, 100)]);
        let t = Track::default();
        let holds = |old: &Scene, now: &Scene| same(&Action::Press { n: 3 }, (old, &t), (now, &t), true);
        assert_eq!(["46 %", "46,5%", "46 % off", "Total 46"].map(|far| holds(&at("Cancel", "45 %"), &at("Cancel", far))), [true, true, false, false]);
        assert!(!holds(&at("15 %", "Tip"), &at("25 %", "Tip")));
    }

    #[test]
    fn clocks_do_not_count() {
        assert_eq!(steady("Skip in 5 s"), steady("Skip in 4 s"));
        assert_eq!(steady("Ends in 1:04:59"), steady("Ends in 1:03:12"));
        assert_eq!(steady("بعد 5 ثانية"), steady("بعد 4 ثانية"));
        for (a, b) in [("report.zip, 3.4 MB/s", "report.zip, 12 kB/s"), ("12.3/45.6 MB, 10 secs left", "12.9/45.6 MB, 9 secs left"), ("9 MB of 45 MB", "10 MB of 45 MB"), ("45% complete", "46% complete")] { assert_eq!(steady(a), steady(b), "{a}"); }
        for (a, b) in [("50 % off", "5 % off"), ("15 %", "25 %"), ("Interest 3.5 %", "Interest 35 %"), ("Delete 3.2 GB", "Delete 500 GB"), ("2 of 3 files", "2 of 300 files")] { assert_ne!(steady(a), steady(b), "{a}"); }
        for (a, b) in [("Delete 5 files", "Delete 500 files"), ("Pay 12.50", "Pay 1250"), ("5 songs", "6 songs"), ("Room 12", "Room 13")] { assert_ne!(steady(a), steady(b)); }
    }
}
