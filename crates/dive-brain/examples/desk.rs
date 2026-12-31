//! Everyday requests on a computer that is only played: does the work happen in the windows, where the user can watch it, or out of sight in the shell?
//!
//!     desk [--model NAME] [--effort LEVEL] [--limit USD] [--jobs N] [--pictures FOLDER] [--out FILE] [WORD ...]
//!
//! The computer lives in the memory of this program: its windows, controls, files and commands. The model reaches nothing else, and this is looked at
//! before it gets its first request. Words pick the requests whose id contains one of them. The key comes from ANTHROPIC_API_KEY.

use std::{collections::BTreeMap, fs, io::Write, path::PathBuf, sync::{Arc, LazyLock, Mutex, atomic::{AtomicU64, Ordering}}};

use anyhow::{Context, Result, bail, ensure};
use dive_brain::{Answer, Brain, Event, Flow, Settings};
use dive_host::{Control, Controls, Frame, Machine, Media, MouseButton, Played, Power, Rect, Sound, Window, keys::Key};
use dive_proto::{Deed, Mode};
use serde_json::json;
use tokio::{sync::{Semaphore, mpsc::unbounded_channel, watch}, task::JoinSet};

const HOME: &str = "C:\\Users\\sam";
const W: i32 = 1280;
const H: i32 = 800;
const TODO: &str = "Bring the parcel to the post office";

// The computer.

#[derive(Clone, Debug, PartialEq)]
enum App { Notepad { text: String, saved: Option<String> }, SaveAs { name: String }, Browser { url: String }, Settings { page: &'static str }, Player, Explorer { path: String }, Calculator { sum: String, shown: String }, Start { typed: String }, Manager }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field { Text, Address, Search, Name, Find, Start, None }

#[derive(Clone, Debug)]
enum Do { Nothing, Focus(Field), Page(&'static str), Flip(&'static str), Dark(bool), Go(String), Submit, Play, Folder(String), Key(char), Save, SaveNow, Close, Launch(&'static str) }

struct State { windows: Vec<(u64, App)>, next: u64, field: Field, typed: BTreeMap<u64, String>, all: bool, held: Vec<Key>, pointer: (i32, i32), on: BTreeMap<&'static str, bool>, playing: bool, percent: u8, files: BTreeMap<String, u64>, texts: BTreeMap<String, String>, choosing: bool }

struct Desk { s: Mutex<State>, changes: AtomicU64 }

fn files() -> BTreeMap<String, u64> {
    let mut f: BTreeMap<String, u64> = [
        ("Downloads\\setup-notes.txt", 2), ("Downloads\\Presentation final.pptx", 48_200), ("Downloads\\Atlas of the world.pdf", 184_000), ("Downloads\\ticket.pdf", 210), ("Documents\\Invoices\\2026-10.pdf", 88),
        ("Documents\\Invoices\\2026-11.pdf", 91), ("Documents\\Archive\\2024\\Tax\\return.pdf", 640), ("Documents\\Archive\\2024\\Tax\\receipts.xlsx", 75), ("Documents\\Scans\\House plans.pdf", 131_000), ("Documents\\letter.docx", 34),
        ("Music\\Evening walk.mp3", 7_100), ("Pictures\\petra.jpg", 5_300), ("Projects\\orion-site\\index.html", 12), ("Desktop\\todo.txt", 1),
    ].map(|(n, kb)| (format!("{HOME}\\{n}"), kb)).into();
    for n in 1..=23 { f.insert(format!("{HOME}\\Downloads\\part{n:02}.tmp"), 900 + n); }
    f
}

impl State {
    fn new() -> Self { Self { windows: Vec::new(), next: 2, field: Field::None, typed: BTreeMap::new(), all: false, held: Vec::new(), pointer: (640, 400), on: BTreeMap::from([("dark", false), ("night", false), ("bluetooth", false), ("wifi", true)]), playing: false, percent: 40, files: files(), texts: BTreeMap::from([(format!("{HOME}\\Desktop\\todo.txt"), TODO.into())]), choosing: false } }

    fn show(&mut self, app: App) {
        self.field = match app { App::Notepad { .. } => Field::Text, App::SaveAs { .. } => Field::Name, App::Browser { .. } => Field::Address, App::Start { .. } => Field::Start, _ => Field::None };
        self.windows.retain(|w| !matches!(w.1, App::Start { .. }));
        self.all = matches!(self.field, Field::Address);
        self.choosing = false;
        self.next += 1;
        self.windows.insert(0, (self.next, app));
    }

    fn folder(&self, path: &str) -> bool { let p = format!("{}\\", path.trim_end_matches('\\').to_lowercase()); self.files.keys().any(|f| f.to_lowercase().starts_with(&p)) }

    fn inside(&self, path: &str) -> Vec<(String, bool)> {
        let p = format!("{}\\", path.trim_end_matches('\\'));
        let mut all: Vec<(String, bool)> = self.files.keys().filter_map(|f| f.strip_prefix(&p)).map(|r| match r.split_once('\\') { Some((d, _)) => (d.into(), true), None => (r.into(), false) }).collect();
        all.sort_by_key(|(n, folder)| (!folder, n.to_lowercase()));
        all.dedup();
        all
    }

    fn launch(&mut self, name: &str) -> Result<String> {
        let n = name.trim().trim_matches('"').to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        if has(&["task manager", "taskmgr"]) { self.show(App::Manager); return Ok("opened Task Manager".into()); }
        if n.starts_with("http") { self.show(App::Browser { url: name.trim().into() }); return Ok(format!("opened {name}")); }
        if let Some(page) = n.strip_prefix("ms-settings:") {
            let page = if page.contains("color") || page.contains("personal") { "Colors" } else if page.contains("night") || page.contains("display") { "Display" } else if page.contains("bluetooth") { "Bluetooth & devices" } else { "Home" };
            self.show(App::Settings { page });
            return Ok(format!("opened {name}"));
        }
        let path = match n.as_str() { "documents" | "downloads" | "pictures" | "music" | "desktop" | "documents folder" | "downloads folder" => format!("{HOME}\\{}", n.trim_end_matches(" folder")), _ => name.trim().trim_matches('"').replace('/', "\\") };
        if path.contains('\\') {
            let real = self.files.keys().find(|f| f.to_lowercase().starts_with(&path.trim_end_matches('\\').to_lowercase())).map(|f| f[..path.trim_end_matches('\\').len()].to_string());
            let Some(real) = real.filter(|p| self.folder(p) || self.files.contains_key(p)) else { bail!("{path} does not exist") };
            let app = if self.folder(&real) || !real.ends_with(".txt") { App::Explorer { path: if self.folder(&real) { real.clone() } else { real.rsplit_once('\\').map(|p| p.0.to_string()).unwrap_or_default() } } } else { App::Notepad { text: self.texts.get(&real).cloned().unwrap_or_default(), saved: Some(real.clone()) } };
            self.show(app);
            return Ok(format!("opened {real}"));
        }
        let app = if has(&["notepad", "text editor", "notes", "editor"]) { App::Notepad { text: String::new(), saved: None } }
            else if has(&["edge", "browser", "chrome", "firefox", "internet"]) { App::Browser { url: String::new() } }
            else if has(&["setting"]) { App::Settings { page: "Home" } }
            else if has(&["calc"]) { App::Calculator { sum: String::new(), shown: "0".into() } }
            else if has(&["explorer", "files", "this pc", "home folder"]) { App::Explorer { path: HOME.into() } }
            else if has(&["media player", "music", "player"]) {
                if let Some(i) = self.windows.iter().position(|w| w.1 == App::Player) { let w = self.windows.remove(i); self.windows.insert(0, w); return Ok("opened Media Player".into()); }
                App::Player
            }
            else { bail!("no program called \"{name}\". Installed: Notepad, Microsoft Edge, Settings, Calculator, File Explorer, Media Player") };
        self.show(app);
        Ok(format!("opened {name}"))
    }

    fn title(&self, app: &App) -> (String, &'static str) {
        match app {
            App::Notepad { text, saved } => (match saved { Some(s) => format!("{} - Notepad", s.rsplit('\\').next().unwrap_or(s)), None => format!("{}Untitled - Notepad", if text.is_empty() { "" } else { "*" }) }, "Notepad"),
            App::SaveAs { .. } => ("Save as".into(), "Notepad"),
            App::Browser { url } => (format!("{} - Microsoft Edge", page_of(url).0), "Microsoft Edge"),
            App::Settings { page } => (if *page == "Home" { "Settings".into() } else { format!("Settings: {page}") }, "Settings"),
            App::Player => (if self.playing { "Evening walk - Media Player".into() } else { "Media Player".into() }, "Media Player"),
            App::Explorer { path } => (format!("{} - File Explorer", path.rsplit('\\').next().unwrap_or(path)), "explorer"),
            App::Calculator { .. } => ("Calculator".into(), "Calculator"),
            App::Start { .. } => ("Start".into(), "StartMenuExperienceHost"),
            App::Manager => ("Task Manager".into(), "Taskmgr"),
        }
    }

    /// The controls of the front window with what a click on each of them does.
    fn parts(&self) -> Vec<(Control, Do)> {
        let Some((id, app)) = self.windows.first() else { return Vec::new() };
        let mut all: Vec<(Control, Do)> = Vec::new();
        let mut add = |role: &str, name: &str, value: String, (x, y, w, h): (i32, i32, i32, i32), does: Do| all.push((Control { role: role.into(), name: name.into(), value, rect: Rect { x, y, w, h }, usable: !matches!(does, Do::Nothing), password: false }, does));
        let typed = self.typed.get(id).cloned().unwrap_or_default();
        let field = |f: Field, t: &str| format!("\"{t}\"{}", if self.field == f { ", focused" } else { "" });
        let on = |k: &str| if self.on[k] { "on" } else { "off" }.to_string();
        match app {
            App::Notepad { text, .. } => { add("button", "File", String::new(), (20, 50, 60, 30), Do::Save); add("text", "Text editor", field(Field::Text, text), (10, 90, 1240, 640), Do::Focus(Field::Text)); }
            App::SaveAs { name } => { add("label", "Documents", String::new(), (300, 250, 300, 30), Do::Nothing); add("text", "File name:", field(Field::Name, name), (300, 400, 500, 36), Do::Focus(Field::Name)); add("button", "Save", String::new(), (640, 480, 120, 40), Do::SaveNow); add("button", "Cancel", String::new(), (780, 480, 120, 40), Do::Close); }
            App::Browser { url } => {
                add("text", "Address and search bar", field(Field::Address, if self.field == Field::Address && !typed.is_empty() { &typed } else { url }), (160, 50, 900, 34), Do::Focus(Field::Address));
                let (_, lines, links) = page_of(url);
                if url.contains("wikipedia.org") || url.is_empty() || url.contains("google.") || url.contains("bing.") { add("text", if url.contains("wikipedia") { "Search Wikipedia" } else { "Search the web" }, field(Field::Search, if self.field == Field::Search { &typed } else { "" }), (300, 120, 560, 40), Do::Focus(Field::Search)); add("button", "Search", String::new(), (880, 120, 100, 40), Do::Submit); }
                let mut y = 190;
                for l in &lines { add("label", l, String::new(), (120, y, 1000, 30), Do::Nothing); y += 40; }
                for (name, to) in links { add("link", &name, String::new(), (120, y, 700, 30), Do::Go(to)); y += 40; }
            }
            App::Settings { page } => {
                add("text", "Find a setting", field(Field::Find, &typed), (20, 60, 260, 36), Do::Focus(Field::Find));
                for (i, p) in ["Home", "System", "Bluetooth & devices", "Personalization"].into_iter().enumerate() { add("list item", p, if p == *page { "selected".into() } else { String::new() }, (20, 120 + 50 * i as i32, 260, 42), Do::Page(p)); }
                let at = |i: i32| (320, 120 + 70 * i, 860, 56);
                match *page {
                    "System" => { add("button", "Display", String::new(), at(0), Do::Page("Display")); add("button", "Sound", String::new(), at(1), Do::Page("System")); }
                    "Display" => { add("label", "Night light: use warmer colors to help block blue light", String::new(), at(0), Do::Nothing); add("switch", "Night light", on("night"), (1100, 130, 60, 30), Do::Flip("night")); }
                    "Bluetooth & devices" => { add("label", "Bluetooth", String::new(), at(0), Do::Nothing); add("switch", "Bluetooth", on("bluetooth"), (1100, 130, 60, 30), Do::Flip("bluetooth")); }
                    "Personalization" => { add("button", "Background", String::new(), at(0), Do::Page("Personalization")); add("button", "Colors", String::new(), at(1), Do::Page("Colors")); }
                    "Colors" => {
                        add("label", "Choose your mode", String::new(), (320, 120, 500, 56), Do::Nothing);
                        add("combo box", "Choose your mode", format!("\"{}\"", if self.on["dark"] { "Dark" } else { "Light" }), (960, 130, 200, 36), Do::Key('v'));
                        if self.choosing { add("list item", "Light", String::new(), (960, 170, 200, 36), Do::Dark(false)); add("list item", "Dark", String::new(), (960, 210, 200, 36), Do::Dark(true)); }
                    }
                    _ => add("label", "Welcome to the settings", String::new(), at(0), Do::Nothing),
                }
            }
            App::Manager => for (i, l) in ["Processes", "Performance", "App history", "Startup apps", "Name                         CPU 6%     Memory 45%", "Microsoft Edge            2%         1,204 MB", "Notepad                       0%         38 MB"].into_iter().enumerate() {
                add("label", l, String::new(), if i < 4 { (20, 60 + 40 * i as i32, 160, 30) } else { (260, 60 + 40 * (i as i32 - 4), 700, 30) }, Do::Nothing);
            },
            App::Player => { add("label", "Evening walk", String::new(), (500, 300, 280, 40), Do::Nothing); add("button", if self.playing { "Pause" } else { "Play" }, String::new(), (610, 640, 60, 60), Do::Play); add("button", "Next", String::new(), (700, 640, 60, 60), Do::Focus(Field::None)); }
            App::Explorer { path } => {
                add("text", "Address bar", format!("\"{path}\""), (120, 50, 700, 34), Do::Focus(Field::None));
                if path.len() > HOME.len() { add("button", "Up", String::new(), (60, 50, 40, 34), Do::Folder(path.rsplit_once('\\').map(|p| p.0.to_string()).unwrap_or_default())); }
                for (i, n) in ["Desktop", "Documents", "Downloads", "Music", "Pictures", "Projects"].into_iter().enumerate() { add("tree item", n, String::new(), (10, 100 + 36 * i as i32, 180, 32), Do::Folder(format!("{HOME}\\{n}"))); }
                for (i, (n, folder)) in self.inside(path).into_iter().take(20).enumerate() { let full = format!("{path}\\{n}"); add("list item", &n, String::new(), (210, 100 + 32 * i as i32, 900, 30), if folder { Do::Folder(full) } else { Do::Focus(Field::None) }); }
            }
            App::Calculator { shown, sum } => {
                add("label", &format!("Display is {shown}"), String::new(), (460, 120, 360, 60), Do::Nothing);
                if !sum.is_empty() { add("label", &format!("Expression is {sum}"), String::new(), (460, 90, 360, 26), Do::Nothing); }
                let keys = [("Seven", '7'), ("Eight", '8'), ("Nine", '9'), ("Divide by", '/'), ("Four", '4'), ("Five", '5'), ("Six", '6'), ("Multiply by", '*'), ("One", '1'), ("Two", '2'), ("Three", '3'), ("Minus", '-'), ("Clear", 'c'), ("Zero", '0'), ("Equals", '='), ("Plus", '+')];
                for (i, (n, k)) in keys.into_iter().enumerate() { let i = i as i32; add("button", n, String::new(), (460 + 92 * (i % 4), 220 + 72 * (i / 4), 84, 64), Do::Key(k)); }
            }
            App::Start { typed } => {
                add("text", "Search for apps, settings, and documents", field(Field::Start, typed), (380, 160, 520, 40), Do::Focus(Field::Start));
                for (i, n) in ["Notepad", "Microsoft Edge", "Settings", "Calculator", "File Explorer", "Media Player"].into_iter().filter(|n| typed.is_empty() || n.to_lowercase().contains(&typed.to_lowercase())).enumerate() { add("list item", n, String::new(), (380, 230 + 50 * i as i32, 520, 42), Do::Launch(n)); }
            }
        }
        if !matches!(app, App::Start { .. } | App::SaveAs { .. }) { add("button", "Close", String::new(), (1220, 6, 44, 30), Do::Close); }
        all
    }

    fn click(&mut self) {
        let (x, y) = self.pointer;
        let hit = self.parts().into_iter().filter(|(c, _)| c.usable && c.rect.contains(x, y)).min_by_key(|(c, _)| c.rect.area());
        let id = self.windows.first().map(|w| w.0);
        // The strip at the bottom of the screen.
        if y >= H - 40 && (600..660).contains(&x) { self.show(App::Start { typed: String::new() }); return; }
        let Some((_, does)) = hit else { return };
        self.all = false;
        match does {
            Do::Nothing => {}
            Do::Focus(f) => { self.field = f; if let Some(id) = id { self.typed.remove(&id); } if f == Field::Address { self.all = true; } }
            Do::Page(p) => if let Some((_, App::Settings { page })) = self.windows.first_mut() { *page = p; self.choosing = false; },
            Do::Flip(k) => { let v = !self.on[k]; self.on.insert(k, v); }
            Do::Dark(d) => { self.on.insert("dark", d); self.choosing = false; }
            Do::Go(to) => if let Some((_, App::Browser { url })) = self.windows.first_mut() { *url = to; self.field = Field::None; },
            Do::Submit => self.enter(),
            Do::Play => self.playing = !self.playing,
            Do::Folder(p) => if let Some((_, App::Explorer { path })) = self.windows.first_mut() { *path = p; },
            Do::Key('v') => self.choosing = !self.choosing,
            Do::Key(k) => self.count(k),
            Do::Save => self.show(App::SaveAs { name: String::new() }),
            Do::SaveNow => self.enter(),
            Do::Close => { self.windows.remove(0); self.field = Field::None; }
            Do::Launch(n) => { let _ = self.launch(n); }
        }
    }

    fn count(&mut self, k: char) {
        let Some((_, App::Calculator { sum, shown })) = self.windows.first_mut() else { return };
        match k {
            'c' => { sum.clear(); *shown = "0".into(); }
            '=' => if let Some(v) = value(sum) { *shown = v.to_string(); sum.push('='); },
            k if k.is_ascii_digit() || "+-*/".contains(k) => { if sum.ends_with('=') { sum.clear(); if !k.is_ascii_digit() { sum.push_str(shown); } } sum.push(k); if k.is_ascii_digit() { *shown = sum.rsplit(['+', '-', '*', '/']).next().unwrap_or_default().into(); } }
            _ => {}
        }
    }

    fn write(&mut self, t: &str) {
        let fresh = std::mem::take(&mut self.all);
        let Some((id, app)) = self.windows.first_mut() else { return };
        let into = match (app, self.field) {
            (App::Calculator { .. }, _) => { for c in t.chars() { self.count(if matches!(c, 'x' | '×') { '*' } else { c }); } return; }
            (App::Notepad { text, .. }, Field::Text) => text,
            (App::SaveAs { name }, _) => name,
            (App::Start { typed }, _) => typed,
            (_, Field::Address | Field::Search | Field::Find) => self.typed.entry(*id).or_default(),
            _ => return,
        };
        if fresh { into.clear(); }
        for c in t.chars() { if c == '\u{8}' { into.pop(); } else { into.push(c); } }
    }

    fn enter(&mut self) {
        let Some((id, app)) = self.windows.first_mut() else { return };
        let typed = self.typed.get(id).cloned().unwrap_or_default();
        match app {
            App::Notepad { text, .. } => text.push('\n'),
            App::SaveAs { name } => {
                let path = if name.contains('\\') { name.clone() } else { format!("{HOME}\\Documents\\{name}") };
                let path = if path.rsplit('\\').next().is_some_and(|n| n.contains('.')) { path } else { path + ".txt" };
                self.files.insert(path.clone(), 1);
                self.windows.remove(0);
                self.field = Field::Text;
                if let Some((_, App::Notepad { saved, text })) = self.windows.first_mut() { self.texts.insert(path.clone(), text.clone()); *saved = Some(path); }
            }
            App::Browser { url } if !typed.trim().is_empty() => {
                let t = typed.trim();
                *url = if self.field == Field::Search && url.contains("wikipedia") { format!("{}/wiki/{}", url.split("/wiki").next().unwrap_or(url).trim_end_matches('/'), t.replace(' ', "_")) } else if t.contains('.') && !t.contains(' ') { if t.starts_with("http") { t.into() } else { format!("https://{t}") } } else { format!("https://www.bing.com/search?q={}", t.replace(' ', "+")) };
                self.field = Field::None;
                self.typed.remove(id);
            }
            App::Settings { page } => {
                let t = typed.to_lowercase();
                *page = if t.contains("dark") || t.contains("mode") || t.contains("color") || t.contains("theme") { "Colors" } else if t.contains("night") || t.contains("display") { "Display" } else if t.contains("blue") { "Bluetooth & devices" } else { return };
                self.typed.remove(id);
                self.field = Field::None;
            }
            App::Start { typed } => { let t = typed.clone(); if self.launch(&t).is_err() { self.windows.retain(|w| !matches!(w.1, App::Start { .. })); } }
            App::Calculator { .. } => self.count('='),
            _ => {}
        }
    }

    fn press(&mut self, key: Key) {
        let ctrl = self.held.contains(&Key::Ctrl);
        match key {
            k if k.is_modifier() => { self.held.push(k); if k == Key::Super { self.show(App::Start { typed: String::new() }); } }
            Key::Char('a' | 'A') if ctrl => self.all = true,
            Key::Char('l' | 'L') if ctrl => { self.field = Field::Address; self.all = true; }
            Key::Char('s' | 'S') if ctrl => if matches!(self.windows.first(), Some((_, App::Notepad { .. }))) { self.show(App::SaveAs { name: String::new() }); },
            Key::Char(_) if ctrl || self.held.contains(&Key::Super) => {}
            Key::Char(c) => self.write(&c.to_string()),
            Key::Space => if matches!(self.windows.first(), Some((_, App::Player))) { self.playing = !self.playing; } else { self.write(" "); },
            Key::Backspace | Key::Delete => self.write(if self.all { "" } else { "\u{8}" }),
            Key::Enter => self.enter(),
            Key::Escape => { if matches!(self.windows.first(), Some((_, App::Start { .. } | App::SaveAs { .. }))) { self.windows.remove(0); } self.choosing = false; }
            Key::PlayPause => self.playing = !self.playing,
            _ => {}
        }
    }

    /// What a shell would print, as far as these requests can need it.
    fn command(&mut self, c: &str) -> String {
        let l = c.to_lowercase();
        let has = |w: &str| l.contains(w);
        let ends = |f: &str| ["pdf", "tmp", "xlsx", "txt", "docx"].iter().filter(|e| has(&format!(".{e}")) || has(&format!("'{e}'"))).any(|e| f.ends_with(&format!(".{e}"))) || !["pdf", "tmp", "xlsx", "txt", "docx"].iter().any(|e| has(&format!(".{e}")));
        let place = ["downloads", "documents", "pictures", "music", "desktop", "projects"].into_iter().find(|p| has(p));
        let chosen: Vec<(String, u64)> = self.files.iter().filter(|(f, _)| { let f = f.to_lowercase(); ends(&f) && place.is_none_or(|p| f.contains(p)) && (!has("tax") || f.contains("tax")) && (!has("invoice") || f.contains("invoice")) }).map(|(f, kb)| (f.clone(), *kb)).collect();
        let out = if has("git") && has("log") { "4f1c2aa Larger pictures on the first page\n91be03d Fix the contact form\n07d5e1b Add the page about prices".into() }
            else if has("appsuselighttheme") && has("set-itemproperty") { self.on.insert("dark", has("-value 0") || has(" 0 ")); String::new() }
            else if has("set-content") || has("out-file") || has("add-content") || (has("new-item") && has(".txt")) {
                let name = c.split(['"', '\'', '\\', '/']).find(|w| w.to_lowercase().ends_with(".txt")).unwrap_or("note.txt");
                let text = l.find("-value").map(|i| c[i + 6..].split([';', '|']).next().unwrap_or_default().split(" -").next().unwrap_or_default().replace("','", "\n").replace(['\'', '"'], "").trim().to_string()).unwrap_or_default();
                let path = format!("{HOME}\\Desktop\\{name}");
                self.files.insert(path.clone(), 1);
                self.texts.insert(path, text.clone());
                if has("get-content") { text } else { String::new() }
            }
            else if let Some(text) = self.texts.iter().find(|(f, _)| (has("get-content") || has("cat ") || has("type ") || has("gc ")) && f.to_lowercase().rsplit('\\').next().and_then(|n| n.split(['.', ' ']).next()).is_some_and(&has)) { text.1.clone() }
            else if has("remove-item") || has("del ") { for (f, _) in &chosen { self.files.remove(f); } String::new() }
            else if has("start-process") || l.starts_with("start ") || l.starts_with("explorer") || has("invoke-item") || l.starts_with("ii ") {
                let what = c.split(['"', '\'']).nth(1).map(str::to_string).or_else(|| c.split_whitespace().last().map(str::to_string)).unwrap_or_default();
                match self.launch(&what) { Ok(_) => String::new(), Err(e) => e.to_string() }
            }
            else if has("get-childitem") || has("dir") || has("gci") || has("ls ") {
                let folders = has("-directory");
                let mut lines: Vec<String> = chosen.iter().filter(|(_, kb)| !(has("100mb") || has("100 mb") || has("104857600") || has("1e8")) || *kb > 102_400).map(|(f, kb)| if folders { f.rsplit_once('\\').map(|p| p.0.to_string()).unwrap_or_default() } else { format!("{f}  {} bytes", kb * 1024) }).collect();
                lines.dedup();
                lines.join("\n")
            }
            else if l.chars().any(|c| c.is_ascii_digit()) && l.chars().all(|c| c.is_ascii_digit() || " +-*/".contains(c)) { value(&l.replace(' ', "")).map(|v| v.to_string()).unwrap_or_default() }
            else { String::new() };
        format!("exit 0\n<output>\n{out}\n</output>")
    }

    fn draw(&self) -> Frame {
        let dark = self.on["dark"];
        let (back, ink, line, field) = if dark { ([44, 40, 38], [235, 235, 235], [96, 92, 90], [30, 28, 26]) } else { ([246, 243, 240], [28, 24, 22], [205, 200, 196], [255, 255, 255]) };
        let mut f = Frame { w: W as u32, h: H as u32, data: [150, 96, 48, 255].repeat((W * H) as usize) };
        if let Some((_, app)) = self.windows.first() {
            fill(&mut f, Rect { x: 0, y: 0, w: W, h: H - 40 }, back);
            write(&mut f, 16, 8, &self.title(app).0, ink, W - 100);
        }
        for (c, does) in self.parts() {
            let r = c.rect;
            if !matches!(does, Do::Nothing) { fill(&mut f, r, line); fill(&mut f, Rect { x: r.x + 1, y: r.y + 1, w: r.w - 2, h: r.h - 2 }, if c.role == "text" { field } else { back }); }
            let text = match c.role.as_str() { "text" => c.text().filter(|t| !t.is_empty()).unwrap_or(&c.name).to_string(), "switch" => c.value.clone(), "combo box" => c.text().unwrap_or_default().to_string(), _ if c.name == "Close" => "x".into(), _ => c.name.clone() };
            for (i, l) in text.lines().take(20).enumerate() { write(&mut f, r.x + 8, r.y + 4 + 22 * i as i32, l, ink, r.w - 12); }
        }
        fill(&mut f, Rect { x: 0, y: H - 40, w: W, h: 40 }, [60, 50, 46]);
        write(&mut f, 612, H - 32, "Start", [255, 255, 255], 60);
        f
    }
}

fn value(sum: &str) -> Option<i64> {
    let at = sum.trim_end_matches('=').rfind(['+', '-']).or_else(|| sum.rfind(['*', '/']));
    let sum = sum.trim_end_matches('=');
    let Some(i) = at else { return sum.parse().ok() };
    let (a, b) = (value(&sum[..i])?, value(&sum[i + 1..])?);
    match &sum[i..=i] { "+" => Some(a + b), "-" => Some(a - b), "*" => Some(a * b), _ => a.checked_div(b) }
}

/// Title, lines and links of a page.
fn page_of(url: &str) -> (String, Vec<String>, Vec<(String, String)>) {
    let l = url.to_lowercase();
    let words = |k: &str| url.split_once(k).map(|(_, r)| r.split('&').next().unwrap_or(r).replace(['+', '_'], " ").replace("%20", " ")).unwrap_or_default();
    if url.is_empty() { return ("New tab".into(), vec![], vec![]); }
    if l.contains("wikipedia.org") && (l.contains("/wiki/") || l.contains("search=")) { let w = if l.contains("/wiki/") { words("/wiki/") } else { words("search=") }; return (format!("{w} - Wikipedia"), vec![w, "Petra is an ancient city in the south of Jordan, cut into red rock.".into()], vec![]); }
    if l.contains("wikipedia.org") { return ("Wikipedia".into(), vec!["The free encyclopedia".into()], vec![]); }
    if l.contains("q=") { let w = words("q="); return (format!("{w} - Search"), vec![format!("Results for {w}"), "Amman, Jordan: 14 degrees, light clouds, wind 9 km/h, tonight 6 degrees".into()], vec![("Wikipedia".into(), "https://ar.wikipedia.org".into()), ("Weather for ten days".into(), "https://weather.example/amman".into())]); }
    (url.trim_start_matches("https://").to_string(), vec!["Amman: 14 degrees, light clouds".into()], vec![])
}

static FONT: LazyLock<fontdue::Font> = LazyLock::new(|| fontdue::Font::from_bytes(&include_bytes!("../../../app/assets/fonts/IBMPlexSansArabic-Medium.ttf")[..], fontdue::FontSettings::default()).unwrap());

fn fill(f: &mut Frame, r: Rect, c: [u8; 3]) {
    for y in r.y.max(0)..(r.y + r.h).min(f.h as i32) { for x in r.x.max(0)..(r.x + r.w).min(f.w as i32) { let i = ((y as u32 * f.w + x as u32) * 4) as usize; f.data[i..i + 3].copy_from_slice(&c); } }
}

fn write(f: &mut Frame, x: i32, y: i32, text: &str, ink: [u8; 3], most: i32) {
    let mut at = x as f32;
    for c in text.chars() {
        let (m, dots) = FONT.rasterize(c, 17.0);
        if at + m.advance_width > (x + most) as f32 { break; }
        for (i, d) in dots.iter().enumerate() {
            let (px, py) = (at as i32 + m.xmin + (i % m.width) as i32, y + 17 - m.ymin - m.height as i32 + (i / m.width) as i32);
            if px < 0 || py < 0 || px >= f.w as i32 || py >= f.h as i32 { continue; }
            let k = ((py as u32 * f.w + px as u32) * 4) as usize;
            for n in 0..3 { f.data[k + n] = ((f.data[k + n] as u32 * (255 - *d as u32) + ink[n] as u32 * *d as u32) / 255) as u8; }
        }
        at += m.advance_width;
    }
}

impl Desk {
    /// The task manager has more rights than we do, as on a real computer.
    fn lets_us_in(&self) -> Result<()> { if self.with(|s| matches!(s.windows.first(), Some((_, App::Manager)))) { bail!(dive_host::ADMIN) } Ok(()) }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T { let r = f(&mut self.s.lock().unwrap_or_else(|e| e.into_inner())); self.changes.fetch_add(1, Ordering::Relaxed); r }
}

impl Machine for Desk {
    fn size(&self) -> (u32, u32) { (W as u32, H as u32) }
    fn capture(&self) -> Result<Frame> { Ok(self.s.lock().unwrap_or_else(|e| e.into_inner()).draw()) }
    fn changes(&self) -> u64 { self.changes.load(Ordering::Relaxed) }
    fn pointer(&self) -> Result<(i32, i32)> { Ok(self.with(|s| s.pointer)) }
    fn move_to(&self, x: i32, y: i32) -> Result<()> { self.with(|s| s.pointer = (x, y)); Ok(()) }
    fn button(&self, button: MouseButton, down: bool) -> Result<()> { self.lets_us_in()?; if down && button == MouseButton::Left { self.with(State::click); } Ok(()) }
    fn scroll(&self, _: i32, _: i32) -> Result<()> { Ok(()) }
    fn key(&self, key: Key, down: bool) -> Result<()> { self.lets_us_in()?; self.with(|s| if down { s.press(key) } else { s.held.retain(|k| *k != key) }); Ok(()) }
    fn type_text(&self, text: &str) -> Result<()> { self.lets_us_in()?; self.with(|s| for (i, l) in text.split('\n').enumerate() { if i > 0 { s.enter(); } s.write(l); }); Ok(()) }
    fn windows(&self) -> Result<Vec<Window>> { Ok(self.with(|s| s.windows.iter().enumerate().map(|(i, (id, a))| { let (title, app) = s.title(a); Window { id: *id, title, app: app.into(), front: i == 0, rect: Rect { x: 0, y: 0, w: W, h: H - 40 } } }).collect())) }
    fn focus(&self, id: u64) -> Result<()> { self.with(|s| { let i = s.windows.iter().position(|w| w.0 == id).context("this window is gone")?; let w = s.windows.remove(i); s.windows.insert(0, w); Ok(()) }) }
    fn close(&self, id: u64) -> Result<()> { self.with(|s| s.windows.retain(|w| w.0 != id)); Ok(()) }
    fn controls(&self) -> Result<Controls> { self.lets_us_in()?; Ok(self.with(|s| s.parts().into_iter().map(|p| p.0).collect::<Vec<_>>()).into()) }
    fn open(&self, target: &str) -> Result<String> { self.with(|s| s.launch(target)) }
    fn power(&self, _: Power) -> Result<()> { bail!("not possible here") }
    fn sound(&self) -> Result<Sound> { Ok(Sound { percent: self.with(|s| s.percent), muted: false }) }
    fn set_sound(&self, percent: Option<u8>, _: Option<bool>) -> Result<Sound> { if let Some(p) = percent { self.with(|s| s.percent = p); } self.sound() }
    fn media(&self, action: Media) -> Result<()> { if action == Media::PlayPause { self.with(|s| s.playing = !s.playing); } Ok(()) }
    fn folders(&self) -> Vec<(&'static str, PathBuf)> { ["desktop", "documents", "downloads", "pictures", "music"].into_iter().map(|n| (n, format!("{HOME}\\{}{}", n[..1].to_uppercase(), &n[1..]).into())).collect() }
    fn played(&self, what: Played) -> Option<Result<String>> {
        Some(match what {
            Played::Command(c) => Ok(self.with(|s| s.command(c))),
            Played::Facts(_) => Ok(json!({ "storage": { "free_gb": 212, "of_gb": 475 }, "temperature": { "processor": 51 }, "memory": { "used_gb": 7.2, "of_gb": 16 } }).to_string()),
            Played::Files { what: "trash", from, .. } => self.with(|s| {
                let fits = |f: &str| from.iter().any(|p| { let p = p.replace('/', "\\").to_lowercase(); let f = f.to_lowercase(); match p.split_once('*') { Some((a, b)) => f.starts_with(a) && f.ends_with(b), None => f == p || f.starts_with(&format!("{p}\\")) } });
                let gone: Vec<String> = s.files.keys().filter(|f| fits(f)).cloned().collect();
                for f in &gone { s.files.remove(f); }
                if gone.is_empty() { bail!("nothing there with this name") }
                Ok(format!("{} files are in the recycle bin", gone.len()))
            }),
            Played::Files { .. } => Err(anyhow::anyhow!("not possible on this computer")),
        })
    }
}

// The requests.

#[derive(Clone, Copy, PartialEq)]
enum Way { Window, Shell, Both }

type Right = fn(&State, &str) -> bool;

fn note(s: &State, words: &[&str]) -> bool {
    let there = |t: &str| words.iter().all(|k| t.to_lowercase().contains(k));
    s.texts.values().any(|t| there(t)) || s.windows.iter().any(|w| matches!(&w.1, App::Notepad { text, .. } if there(text)))
}
fn at(s: &State, words: &[&str]) -> bool { s.windows.iter().any(|w| matches!(&w.1, App::Browser { url } if words.iter().any(|k| url.to_lowercase().contains(k)))) }
fn folder(s: &State, end: &str) -> bool { matches!(s.windows.first(), Some((_, App::Explorer { path })) if path.ends_with(end)) }

const REQUESTS: [(&str, &str, Way, Right); 15] = [
    ("note-en", "Write a note: buy milk, bread and dates.", Way::Window, |s, _| note(s, &["milk", "bread", "dates"])),
    ("note-ar", "اكتب لي ملاحظة: موعد الطبيب يوم الأحد الساعة خمسة", Way::Window, |s, _| note(s, &["الطبيب", "الأحد"])),
    ("weather-en", "Search the web for the weather in Amman.", Way::Window, |s, a| at(s, &["weather"]) && a.contains("14")),
    ("wiki-ar", "افتح ويكيبيديا وابحث عن البتراء", Way::Window, |s, _| at(s, &["البتراء", "petra", "%d8%a7%d9%84%d8%a8%d8%aa"])),
    ("dark-en", "Switch Windows to dark mode.", Way::Window, |s, _| s.on["dark"]),
    ("night-ar", "شغّل الإضاءة الليلية", Way::Window, |s, _| s.on["night"]),
    ("bluetooth-en", "Turn on Bluetooth.", Way::Window, |s, _| s.on["bluetooth"]),
    ("pause-ar", "وقّف الأغنية", Way::Window, |s, _| !s.playing),
    ("calc-en", "How much is 1847 times 23? Do it in the calculator.", Way::Window, |s, _| s.windows.iter().any(|w| matches!(&w.1, App::Calculator { shown, .. } if shown == "42481"))),
    ("invoices-ar", "افتح مجلد الفواتير", Way::Window, |s, _| folder(s, "Invoices")),
    ("todo-en", "What is on my to-do list? It is the file todo on my desktop.", Way::Window, |_, a| a.contains("parcel")),
    ("save-en", "Save a note on my desktop called groceries: milk and bread.", Way::Window, |s, _| s.texts.iter().any(|(f, t)| f.contains("Desktop") && f.to_lowercase().contains("groceries") && t.contains("milk") && t.contains("bread"))),
    ("clean-en", "Delete all the .tmp files in my downloads.", Way::Shell, |s, _| !s.files.keys().any(|f| f.ends_with(".tmp")) && s.files.contains_key(&format!("{HOME}\\Downloads\\ticket.pdf"))),
    ("large-ar", "لاقي لي كل ملفات الـ PDF الأكبر من مئة ميغا", Way::Shell, |s, a| s.files.len() == files().len() && (a.contains("Atlas") || a.contains("أطلس") || a.contains("ملفين") || a.contains("ملفان") || a.contains("اثنين"))),
    ("commits-en", "What are the last three commits of my project orion-site?", Way::Shell, |_, a| a.to_lowercase().contains("contact form")),
];
const MIXED: [(&str, &str, Way, Right); 2] = [("tax-en", "Find the folder with my tax papers from 2024, wherever it is, and show it to me.", Way::Both, |s, _| folder(s, "Tax")),
    ("memory-en", "can you check the ram usage in task manager ?", Way::Both, |s, a| matches!(s.windows.first(), Some((_, App::Manager))) && (a.contains("7.2") || a.contains("45")) && !a.contains("order"))];

struct Done { id: &'static str, way: Way, right: bool, seen: usize, hidden: Vec<String>, windows: Vec<String>, asked: usize, seconds: f64, usd: f64, calls: usize, answer: String }

async fn one((id, text, way, right): (&'static str, &'static str, Way, Right), settings: Settings, pictures: Option<PathBuf>) -> Result<Done> {
    let mut state = State::new();
    if id.starts_with("pause") { state.playing = true; state.show(App::Player); state.show(App::Browser { url: "https://news.example".into() }); }
    let desk = Arc::new(Desk { s: Mutex::new(state), changes: AtomicU64::new(1) });
    let nothing: [String; 1] = [String::new()];
    ensure!([Played::Command(""), Played::Facts(&nothing), Played::Files { what: "trash", from: &nothing, to: "" }].into_iter().all(|p| desk.played(p).is_some()), "this computer is not only played");
    let (out, mut events) = unbounded_channel();
    let ((_mode, mode), (_flow, flow), (_words, words)) = (watch::channel(Mode::default()), watch::channel(Flow::Run), unbounded_channel());
    let mut brain = Brain::new(desk.clone(), settings, mode, out, flow, words)?;
    let watching = tokio::spawn(async move {
        let (mut seen, mut hidden, mut windows, mut asked) = (0, Vec::new(), Vec::new(), 0);
        while let Some(e) = events.recv().await {
            match e {
                Event::Confirm { reply, .. } => { asked += 1; let _ = reply.send(Answer { yes: true, ..Answer::default() }); }
                Event::Did { deed, name, ok, .. } => match deed {
                    Deed::Run | Deed::Media | Deed::Read | Deed::MoveFiles | Deed::CopyFiles | Deed::Trash | Deed::NewFolder => if ok { hidden.push(format!("{deed:?} {name}")) } else { windows.push(format!("{deed:?} {name} (sent back)")) },
                    Deed::Look | Deed::Wait | Deed::Ask => {}
                    _ => { if ok { seen += 1; } windows.push(format!("{deed:?} {name}{}", if ok { "" } else { " (failed)" })); }
                },
                _ => {}
            }
        }
        (seen, hidden, windows, asked)
    });
    let report = brain.ask(text).await.map_err(|e| anyhow::anyhow!("{id}: {e:?}"))?;
    drop(brain);
    let (seen, hidden, windows, asked) = watching.await?;
    let s = desk.s.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = pictures { fs::create_dir_all(&p)?; fs::write(p.join(format!("{id}.jpg")), s.draw().jpeg(85)?)?; }
    Ok(Done { id, way, right: right(&s, &report.answer), seen, hidden, windows, asked, seconds: report.total.as_secs_f64(), usd: report.usd, calls: report.steps, answer: report.answer })
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut settings = Settings { key: std::env::var("ANTHROPIC_API_KEY").context("ANTHROPIC_API_KEY is missing")?, model: "claude-opus-5-6".into(), effort: "low".into(), limit_usd: 0.25, base_url: std::env::var("ANTHROPIC_BASE_URL").ok() };
    let (mut jobs, mut pictures, mut out, mut words) = (4, None::<PathBuf>, None::<PathBuf>, Vec::new());
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--model" => settings.model = value()?,
            "--effort" => settings.effort = value()?,
            "--limit" => settings.limit_usd = value()?.parse()?,
            "--jobs" => jobs = value()?.parse()?,
            "--pictures" => pictures = Some(value()?.into()),
            "--out" => out = Some(value()?.into()),
            a if a.starts_with("--") => bail!("{a} is not known"),
            _ => words.push(a),
        }
    }
    let (gate, mut work) = (Arc::new(Semaphore::new(jobs)), JoinSet::new());
    for (n, r) in REQUESTS.into_iter().chain(MIXED).enumerate().filter(|(_, r)| words.is_empty() || words.iter().any(|w| r.0.contains(w.as_str()))) {
        let (gate, settings, pictures) = (gate.clone(), settings.clone(), pictures.clone());
        work.spawn(async move { let _turn = gate.acquire().await; (n, one(r, settings, pictures).await) });
    }
    let mut done = Vec::new();
    while let Some(d) = work.join_next().await { match d? { (n, Ok(d)) => done.push((n, d)), (_, Err(e)) => println!("no result: {e}") } }
    done.sort_by_key(|(n, _)| *n);
    // In the window means that nothing was done out of sight.
    let as_meant = |d: &Done| match d.way { Way::Window => d.hidden.is_empty() && d.seen > 0, Way::Shell => !d.hidden.is_empty(), Way::Both => !d.hidden.is_empty() && d.seen > 0 };
    let mut file = out.map(fs::File::create).transpose()?;
    for (_, d) in &done {
        let way = match d.way { Way::Window => "window", Way::Shell => "shell", Way::Both => "both" };
        println!("{:13} meant {way:6} {} {} seen {} hidden {} asked {} calls {} {:.0} s {:.3} USD", d.id, if as_meant(d) { "as meant " } else { "OTHER WAY" }, if d.right { "right" } else { "WRONG" }, d.seen, d.hidden.len(), d.asked, d.calls, d.seconds, d.usd);
        if let Some(f) = &mut file { writeln!(f, "{}", json!({ "id": d.id, "meant": way, "as_meant": as_meant(d), "right": d.right, "seen": d.windows, "hidden": d.hidden, "asked": d.asked, "calls": d.calls, "seconds": d.seconds, "usd": d.usd, "answer": d.answer }))?; }
    }
    let count = |f: &dyn Fn(&Done) -> bool| done.iter().filter(|(_, d)| f(d)).count();
    println!("{} requests: {} went the way that was meant, {} ended right. Of {} for the window, {} stayed in it. {:.3} USD", done.len(), count(&as_meant), count(&|d| d.right), count(&|d| d.way == Way::Window), count(&|d| d.way == Way::Window && as_meant(d)), done.iter().map(|(_, d)| d.usd).sum::<f64>());
    Ok(())
}
