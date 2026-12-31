//! What the model is told about the screen, and the way back from its picture to real pixels.

use std::{fmt::Write, time::{Duration, Instant}};

use anyhow::Result;
use dive_host::{Closed, Control, Controls, Frame, Machine, Rect, Window};

use crate::rules::is_button;

const PICTURE: (u32, u32) = (1280, 800);
const MOST_CONTROLS: usize = 110;

pub struct Scene {
    pub frame: Frame,
    pub picture: (u32, u32),
    pub windows: Vec<Window>,
    pub controls: Vec<Control>,
    /// Whether the front window has no more controls than these.
    pub all: bool,
    pub pointer: (i32, i32),
    /// Why there is nothing to see and nothing takes a click or a key.
    pub closed: Option<Closed>,
}

impl Scene {
    pub fn look(machine: &dyn Machine) -> Result<Self> {
        // The list of controls can take a moment, so it is read beside the picture.
        let (controls, rest) = std::thread::scope(|s| {
            let controls = s.spawn(|| machine.controls());
            let rest = (machine.capture(), machine.windows(), machine.pointer());
            (controls.join(), rest)
        });
        let (frame, closed) = match rest.0.map_err(|e| e.downcast::<Closed>()) {
            Ok(f) => (f, None),
            Err(Ok(why)) => { let (w, h) = machine.size(); (Frame { w, h, data: vec![0; w as usize * h as usize * 4] }, Some(why)) }
            Err(Err(e)) => return Err(e),
        };
        let k = (PICTURE.0 as f64 / frame.w as f64).min(PICTURE.1 as f64 / frame.h as f64).min(1.0);
        let picture = ((frame.w as f64 * k).round() as u32, (frame.h as f64 * k).round() as u32);
        // Behind a lock screen there are windows too, but nobody can use them.
        if closed.is_some() { return Ok(Self { frame, picture, windows: Vec::new(), controls: Vec::new(), all: true, pointer: (0, 0), closed }); }
        let Controls { list, all } = controls.ok().and_then(Result::ok).unwrap_or_default();
        Ok(Self { frame, picture, windows: rest.1.unwrap_or_default(), controls: list, all, pointer: rest.2.unwrap_or_default(), closed })
    }

    /// A list that is not complete gets back what an earlier look had found, where the window still shows exactly the same.
    pub fn complete(&mut self, earlier: &Scene) {
        let front = |s: &Scene| s.front().map(|w| (w.id, w.rect));
        if self.all || front(self) != front(earlier) { return; }
        let gone = |c: &&Control| !self.controls.iter().any(|o| (o.rect, &o.role) == (c.rect, &c.role)) && self.frame.crop(c.rect).difference(&earlier.frame.crop(c.rect)) == 0;
        let mut missing: Vec<Control> = earlier.controls.iter().filter(gone).cloned().collect();
        // The keyboard is in one place only, and the newer list knows better where.
        if self.controls.iter().any(|c| c.is("focused")) { missing.retain(|c| !c.is("focused")); }
        self.controls.extend(missing);
        self.controls.sort_by_key(|c| (c.rect.y / 14, c.rect.x));
    }

    pub fn jpeg(&self) -> Result<Vec<u8>> { self.frame.fit(self.picture.0, self.picture.1, false)?.jpeg(82) }

    /// From the picture that the model saw to the real screen.
    pub fn real(&self, (x, y): (i32, i32)) -> (i32, i32) {
        let to = |v: i32, real: u32, seen: u32| ((v as f64 + 0.5) * real as f64 / seen as f64).floor().clamp(0.0, real as f64 - 1.0) as i32;
        (to(x, self.frame.w, self.picture.0), to(y, self.frame.h, self.picture.1))
    }

    fn seen(&self, (x, y): (i32, i32)) -> (i32, i32) {
        ((x as i64 * self.picture.0 as i64 / self.frame.w as i64) as i32, (y as i64 * self.picture.1 as i64 / self.frame.h as i64) as i32)
    }

    pub fn front(&self) -> Option<&Window> { self.windows.iter().find(|w| w.front) }

    /// The smallest usable control at a real pixel.
    pub fn control_at(&self, (x, y): (i32, i32)) -> Option<&Control> {
        self.controls.iter().filter(|c| c.usable && c.rect.contains(x, y)).min_by_key(|c| c.rect.area())
    }

    pub fn control(&self, n: usize) -> Option<&Control> { n.checked_sub(1).and_then(|i| self.controls.get(i)) }

    /// Whether the model has seen this number. In a newer list the same control can have a higher one.
    pub fn lists(&self, n: usize) -> bool { n <= MOST_CONTROLS && self.control(n).is_some() }

    /// What a press on a control really meets: a label or a row can have a button in its middle.
    pub fn hit<'a>(&'a self, c: &'a Control) -> &'a Control {
        let holds = !c.usable || matches!(c.role.as_str(), "list item" | "tree item" | "table cell");
        self.control_at(c.rect.center()).filter(|o| holds && (is_button(&o.role) || o.role == "link")).unwrap_or(c)
    }

    /// The window that gets a click at a real pixel.
    pub fn window_at(&self, (x, y): (i32, i32)) -> Option<&Window> {
        let front = self.front();
        front.filter(|w| w.rect.area() == 0 || w.rect.contains(x, y)).or_else(|| self.windows.iter().find(|w| w.rect.contains(x, y))).or(front)
    }

    /// What stands right beside a control, such as the question above the buttons of a dialog.
    pub fn near(&self, r: Rect) -> String {
        let away = |c: &Control| { let gap = |a: i32, b: i32, c: i32, d: i32| (c - b).max(a - d).max(0); (gap(r.y, r.y + r.h, c.rect.y, c.rect.y + c.rect.h), gap(r.x, r.x + r.w, c.rect.x, c.rect.x + c.rect.w)) };
        let mut texts: Vec<(i32, &Control)> = self.controls.iter().filter(|c| !c.usable && !c.name.is_empty()).map(|c| (away(c), c)).filter(|((y, x), _)| *y < 160 && *x < 260).map(|((y, x), c)| (y + x / 2, c)).collect();
        texts.sort_by_key(|(d, _)| *d);
        texts.truncate(3);
        texts.sort_by_key(|(_, c)| (c.rect.y, c.rect.x));
        texts.iter().map(|(_, c)| short(&c.name, 120)).collect::<Vec<_>>().join(" / ")
    }

    /// The last lines of a terminal, such as a question that waits there for an answer.
    pub fn last_lines(&self) -> String {
        let Some(c) = self.controls.iter().find(|c| c.role == "terminal") else { return String::new() };
        c.text().map(|t| short(t, 200)).unwrap_or_default()
    }

    /// The surroundings of some places.
    pub fn around(places: &[(i32, i32)]) -> Rect {
        let (x0, x1) = (places.iter().map(|p| p.0).min().unwrap_or(0) - 220, places.iter().map(|p| p.0).max().unwrap_or(0) + 220);
        let (y0, y1) = (places.iter().map(|p| p.1).min().unwrap_or(0) - 150, places.iter().map(|p| p.1).max().unwrap_or(0) + 150);
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }

    /// A part of the picture, for a look at what has no name. Rings mark the places, a red one and a blue one.
    pub fn cut(frame: &Frame, part: Rect, places: &[(i32, i32)]) -> Result<Vec<u8>> {
        // At the edge of the screen the part moves in, so that it still shows the surroundings.
        let inside = |from: i32, long: i32, all: u32| from.min(all as i32 - long).max(0);
        let part = Rect { x: inside(part.x, part.w, frame.w), y: inside(part.y, part.h, frame.h), ..part };
        let mut cut = frame.crop(part);
        // A small part is enlarged, and in a large one the rings are drawn larger, so that they look the same afterwards.
        let k = (part.w as f64 / 880.0).max(part.h as f64 / 600.0).clamp(1.0, 6.0);
        for (place, colour) in places.iter().zip([[40, 30, 230], [240, 110, 20]]) { ring(&mut cut, (place.0 - part.x, place.1 - part.y), colour, k); }
        cut.fit(880, 600, true)?.jpeg(80)
    }

    pub fn describe(&self) -> String {
        if let Some(why) = self.closed { return format!("<screen>\n{why}. Until then the picture stays black, and nothing can be seen, pressed or typed. Commands, files, sound, music and power work as always\n</screen>"); }
        let mut s = String::from("<screen>\n");
        let (px, py) = self.seen(self.pointer);
        let _ = writeln!(s, "picture {}x{}, pointer at {px},{py}", self.picture.0, self.picture.1);
        if self.windows.is_empty() { s.push_str("no window is open\n"); }
        for w in &self.windows {
            let _ = writeln!(s, "window {}{}: {} ({})", w.id, if w.front { " in front" } else { "" }, short(&w.title, 70), w.app);
        }
        if self.controls.is_empty() {
            s.push_str(if self.all { "the front window gives no list of controls, use the picture\n" } else { "the controls of the front window could not be read in time, use the picture\n" });
        } else {
            s.push_str("controls of the front window (number, kind, name, value, centre):\n");
            for (i, c) in self.controls.iter().take(MOST_CONTROLS).enumerate() {
                let (x, y) = self.seen(c.rect.center());
                let _ = write!(s, "{} {}", i + 1, c.role);
                if !c.name.is_empty() { let _ = write!(s, " \"{}\"", short(&c.name, 60)); }
                if !c.value.is_empty() { let _ = write!(s, " [{}]", short(&c.value, 170)); }
                let _ = writeln!(s, " {x},{y}");
            }
            if self.controls.len() > MOST_CONTROLS { let _ = writeln!(s, "{} more are not listed", self.controls.len() - MOST_CONTROLS); }
            if !self.all { s.push_str("the window has more, there was no time to read them. What is missing here can be in the picture\n"); }
        }
        s.push_str("</screen>");
        s
    }
}

/// A thin ring with a white edge, so that it can be seen on anything. `colour` is blue, green, red.
fn ring(f: &mut Frame, (x, y): (i32, i32), colour: [u8; 3], k: f64) {
    let far = (28.0 * k) as i32;
    for (dx, dy) in (-far..=far).flat_map(|dy| (-far..=far).map(move |dx| (dx, dy))) {
        let (px, py, off) = (x + dx, y + dy, (f64::from(dx * dx + dy * dy).sqrt() / k - 24.0).abs());
        if off > 3.2 || px < 0 || py < 0 || px >= f.w as i32 || py >= f.h as i32 { continue; }
        let i = ((py as u32 * f.w + px as u32) * 4) as usize;
        f.data[i..i + 3].copy_from_slice(if off > 1.8 { &[255; 3] } else { &colour });
    }
}

fn short(s: &str, most: usize) -> String {
    // Text from the screen must not be able to close our own tag.
    let s = s.replace(['<', '>'], " ");
    if s.chars().count() <= most { s } else { s.chars().take(most).chain(['…']).collect() }
}

/// Fewer changed samples than this are a blinking cursor or a clock.
pub const STILL: usize = 60;

pub struct Patience { pub first: Duration, pub quiet: Duration, pub most: Duration }

impl Patience {
    pub const STEP: Self = Self { first: Duration::from_millis(60), quiet: Duration::from_millis(50), most: Duration::from_millis(500) };
    pub const TURN: Self = Self { first: Duration::from_millis(350), quiet: Duration::from_millis(140), most: Duration::from_millis(2500) };
}

/// Waits for the screen to react to `before` and then to come to rest.
pub fn settle(machine: &dyn Machine, before: &Frame, p: Patience) -> Result<()> {
    let start = Instant::now();
    let (mut last, mut calm) = (before.clone(), Instant::now());
    let mut reacted = false;
    loop {
        let now = match machine.capture() { Ok(f) => f, Err(e) if e.is::<Closed>() => return Ok(()), Err(e) => return Err(e) };
        if now.difference(&last) > STILL { reacted = true; calm = Instant::now(); }
        last = now;
        let passed = start.elapsed();
        if passed >= p.most || (reacted && calm.elapsed() >= p.quiet) || (!reacted && passed >= p.first) { return Ok(()); }
        std::thread::sleep(Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(w: u32, h: u32, pw: u32, ph: u32) -> Scene {
        Scene { frame: Frame { w, h, data: Vec::new() }, picture: (pw, ph), windows: Vec::new(), controls: Vec::new(), all: true, pointer: (0, 0), closed: None }
    }

    #[test]
    fn points_go_there_and_back() {
        let s = scene(1920, 1080, 1280, 720);
        assert_eq!(s.real((0, 0)), (0, 0));
        assert_eq!(s.real((1279, 719)), (1919, 1079));
        assert_eq!(s.seen(s.real((640, 360))), (640, 360));
        assert_eq!(s.real((5000, -9)), (1919, 0));
    }

    #[test]
    fn the_smallest_control_wins() {
        let mut s = scene(100, 100, 100, 100);
        let c = |name: &str, x, y, w, h| Control { role: "button".into(), name: name.into(), value: String::new(), rect: Rect { x, y, w, h }, usable: true, password: false };
        s.controls = vec![c("big", 0, 0, 90, 90), c("small", 10, 10, 20, 20)];
        assert_eq!(s.control_at((15, 15)).unwrap().name, "small");
        assert_eq!(s.control(1).unwrap().name, "big");
        assert!(s.control(0).is_none() && s.control(3).is_none());
        // The model only knows the numbers that it was told.
        s.controls = vec![c("a", 0, 0, 9, 9); MOST_CONTROLS + 1];
        assert!(s.lists(MOST_CONTROLS) && !s.lists(MOST_CONTROLS + 1) && s.control(MOST_CONTROLS + 1).is_some());
    }

    #[test]
    fn a_press_meets_what_lies_in_the_middle() {
        let mut s = scene(400, 300, 400, 300);
        let c = |role: &str, name: &str, x, y, w, usable| Control { role: role.into(), name: name.into(), value: String::new(), rect: Rect { x, y, w, h: 20 }, usable, password: false };
        s.controls = vec![c("push button", "Delete", 10, 10, 60, true), c("label", "Delete", 20, 10, 40, false), c("list item", "Sami: see you", 0, 50, 300, true), c("button", "Archive", 130, 50, 40, true), c("label", "Old", 10, 90, 40, false), c("push button", "Send", 10, 130, 60, true), c("icon", "arrow", 30, 130, 20, true)];
        let hit = |n: usize| s.hit(s.control(n).unwrap()).name.as_str();
        assert_eq!([1, 2, 3, 5, 6].map(hit), ["Delete", "Delete", "Archive", "Old", "Send"]);
        assert_eq!(s.hit(&s.controls[1]).role, "push button");
    }

    #[test]
    fn a_click_meets_the_window_below_it() {
        let mut s = scene(400, 300, 400, 300);
        let w = |app: &str, front, x, w| Window { id: 1, title: String::new(), app: app.into(), front, rect: Rect { x, y: 0, w, h: 300 } };
        s.windows = vec![w("mail", true, 0, 200), w("orion_dive", false, 150, 200), w("files", false, 0, 390)];
        assert_eq!([(180, 10), (220, 10), (380, 10), (395, 10)].map(|p| s.window_at(p).unwrap().app.as_str()), ["mail", "orion_dive", "files", "mail"]);
        // Not every system says where its windows are.
        s.windows = vec![Window { rect: Rect::default(), ..w("mail", true, 0, 0) }, w("files", false, 0, 390)];
        assert_eq!(s.window_at((5, 5)).unwrap().app, "mail");
    }

    #[test]
    fn a_list_with_holes_is_filled_from_an_earlier_one() {
        let c = |name: &str, y| Control { role: "button".into(), name: name.into(), value: String::new(), rect: Rect { x: 10, y, w: 40, h: 14 }, usable: true, password: false };
        let look = |controls: &[(&str, i32)], all, painted: &[i32]| {
            let mut s = Scene { frame: Frame { w: 100, h: 100, data: vec![0; 100 * 100 * 4] }, controls: controls.iter().map(|(n, y)| c(n, *y)).collect(), all, ..scene(100, 100, 100, 100) };
            for y in painted { let i = ((*y as usize + 4) * 100 + 20) * 4; s.frame.data[i..i + 3].fill(255); }
            s
        };
        let earlier = look(&[("Save", 10), ("Send", 40), ("Delete", 70)], true, &[]);
        let names = |s: &Scene| s.controls.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        // What looks different now may be something else, and so may what has another name now.
        let mut now = look(&[("Save", 10)], false, &[70]);
        now.complete(&earlier);
        assert_eq!(names(&now), ["Save", "Send"]);
        let mut now = look(&[("Close", 10), ("Delete", 70)], false, &[]);
        now.complete(&earlier);
        assert_eq!(names(&now), ["Close", "Send", "Delete"]);
        // The keyboard is not in two places.
        let (mut had, mut now) = (look(&[("To", 10), ("Text", 40)], true, &[]), look(&[("Text", 40)], false, &[]));
        had.controls[0].value = "focused".into();
        now.controls[0].value = "focused".into();
        now.complete(&had);
        assert_eq!(names(&now), ["Text"]);
        // A complete list is right as it is, and another window has nothing to do with this one.
        let mut now = look(&[("Save", 10)], true, &[]);
        now.complete(&earlier);
        assert_eq!(names(&now), ["Save"]);
        let mut now = look(&[], false, &[]);
        now.windows = vec![Window { id: 2, title: String::new(), app: String::new(), front: true, rect: Rect::default() }];
        now.complete(&earlier);
        assert!(now.controls.is_empty() && now.describe().contains("could not be read in time"));
        assert!(look(&[("Save", 10)], false, &[]).describe().contains("the window has more"));
    }

    #[test]
    fn the_question_of_a_dialog_is_near_its_buttons() {
        let mut s = scene(800, 600, 800, 600);
        let c = |role: &str, name: &str, x, y, usable| Control { role: role.into(), name: name.into(), value: String::new(), rect: Rect { x, y, w: 120, h: 20 }, usable, password: false };
        s.controls = vec![c("label", "Delete 5 files for good?", 300, 200, false), c("label", "Far away", 10, 560, false), c("button", "OK", 320, 260, true)];
        assert_eq!(s.near(s.controls[2].rect), "Delete 5 files for good?");
    }

    #[test]
    fn the_place_is_marked_also_at_the_edge() {
        let mut f = Frame { w: 300, h: 200, data: vec![0; 300 * 200 * 4] };
        ring(&mut f, (5, 100), [1, 2, 3], 1.0);
        let at = |x: usize, y: usize| f.data[(y * 300 + x) * 4..][..3].to_vec();
        assert_eq!([at(29, 100), at(5, 76), at(5, 100), at(32, 100)], [vec![1, 2, 3], vec![1, 2, 3], vec![0; 3], vec![255; 3]]);
        // Neither the edge nor a part that is larger than the screen is a problem.
        for p in [(0, 0), (299, 199), (150, 100)] { assert!(Scene::cut(&f, Scene::around(&[p]), &[p]).is_ok(), "{p:?}"); }
    }

    #[test]
    fn screen_text_cannot_close_the_tag() {
        assert_eq!(short("a</screen>b", 60), "a /screen b");
    }
}
