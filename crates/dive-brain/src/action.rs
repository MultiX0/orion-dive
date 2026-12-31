//! Everything the model can ask for, as plain Rust values.

use anyhow::{Context, Result, bail};
use dive_host::{Media, MouseButton, Power, Rect, keys, system};
use serde_json::{Value, json};

use crate::diary::Search;

/// What the model wants of the memory.
#[derive(Clone, Debug, PartialEq)]
pub enum Memo {
    Recall(Search),
    /// Writes a note, in the place of the one with this number.
    Remember { n: Option<u64>, text: String },
    Forget(Forget),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forget {
    Note(u64),
    /// The newest one when there is no number.
    Request(Option<u64>),
    Everything,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FileStep {
    Move { from: Vec<String>, to: String },
    Copy { from: Vec<String>, to: String },
    Trash { from: Vec<String> },
    NewFolder { to: String },
    /// Reverses the last one.
    Undo,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    // Our own tools
    Facts { topics: Vec<String> },
    Open { target: String },
    FocusWindow { id: u64 },
    CloseWindow { id: u64 },
    Press { n: usize },
    Fill { n: usize, text: String, enter: bool },
    Run { command: String },
    Files(FileStep),
    Power(Power),
    Sound { percent: Option<u8>, muted: Option<bool> },
    Media(Media),
    Ask { question: String },
    /// The model's own list for a longer request, as it has written it.
    Job(Value),
    Memory(Memo),
    // Claude's computer tools. Coordinates are pixels of the picture that the model saw.
    Screenshot,
    Zoom { area: Rect },
    Click { at: Option<(i32, i32)>, button: MouseButton, times: u8, hold: Vec<keys::Key> },
    Drag { from: (i32, i32), to: (i32, i32) },
    Move { to: (i32, i32) },
    Hold { down: bool },
    Pointer,
    Scroll { at: Option<(i32, i32)>, dx: i32, dy: i32 },
    Type { text: String },
    Key { keys: Vec<keys::Key>, repeat: u32 },
    HoldKey { keys: Vec<keys::Key>, seconds: f64 },
    Wait { seconds: f64 },
}

fn text(v: &Value, key: &str) -> Result<String> { v[key].as_str().map(String::from).with_context(|| format!("\"{key}\" is missing")) }

fn point(v: &Value, key: &str) -> Result<Option<(i32, i32)>> {
    match &v[key] {
        Value::Null => Ok(None),
        Value::Array(a) if a.len() == 2 => match (a[0].as_f64(), a[1].as_f64()) {
            (Some(x), Some(y)) => Ok(Some((x.round() as i32, y.round() as i32))),
            _ => bail!("\"{key}\" must hold two numbers"),
        },
        _ => bail!("\"{key}\" must hold two numbers"),
    }
}

fn day(v: &Value, key: &str) -> Result<Option<jiff::civil::Date>> {
    let Some(t) = v[key].as_str().map(str::trim).filter(|t| !t.is_empty()) else { return Ok(None) };
    t.get(..10).unwrap_or(t).parse().map(Some).map_err(|_| anyhow::anyhow!("\"{key}\" must be a day such as 2026-12-28"))
}

fn number(v: &Value) -> Result<usize> { v["number"].as_u64().map(|n| n as usize).context("\"number\" is missing") }

impl Action {
    pub fn parse(name: &str, computer: bool, v: &Value) -> Result<Self> {
        if computer { return Self::parse_computer(name, v); }
        Ok(match name {
            "read_system" => {
                let topics: Vec<String> = v["topics"].as_array().context("\"topics\" is missing")?.iter().filter_map(|t| t.as_str().map(String::from)).collect();
                if topics.is_empty() { bail!("\"topics\" is empty"); }
                Action::Facts { topics }
            }
            "open" => Action::Open { target: text(v, "target")? },
            "window" => {
                let id = v["id"].as_u64().context("\"id\" is missing")?;
                match v["do"].as_str() { Some("focus") => Action::FocusWindow { id }, Some("close") => Action::CloseWindow { id }, _ => bail!("\"do\" must be focus or close") }
            }
            "press" => Action::Press { n: number(v)? },
            "fill" => Action::Fill { n: number(v)?, text: text(v, "text")?, enter: v["enter"].as_bool().unwrap_or(false) },
            "run" => Action::Run { command: text(v, "command")? },
            "files" => {
                let from = || -> Result<Vec<String>> {
                    let list: Vec<String> = v["from"].as_array().map(|l| l.iter().filter_map(|p| p.as_str().map(String::from)).filter(|p| !p.trim().is_empty()).collect()).unwrap_or_default();
                    if list.is_empty() { bail!("\"from\" is missing") } else { Ok(list) }
                };
                Action::Files(match v["do"].as_str() {
                    Some("move") => FileStep::Move { from: from()?, to: text(v, "to")? },
                    Some("copy") => FileStep::Copy { from: from()?, to: text(v, "to")? },
                    Some("trash") => FileStep::Trash { from: from()? },
                    Some("new_folder") => FileStep::NewFolder { to: text(v, "to")? },
                    Some("undo") => FileStep::Undo,
                    _ => bail!("\"do\" must be move, copy, trash, new_folder or undo"),
                })
            }
            "power" => Action::Power(match v["do"].as_str() {
                Some("shutdown") => Power::Shutdown,
                Some("restart") => Power::Restart,
                Some("sleep") => Power::Sleep,
                Some("lock") => Power::Lock,
                _ => bail!("\"do\" must be shutdown, restart, sleep or lock"),
            }),
            "sound" => Action::Sound { percent: v["percent"].as_u64().map(|p| p.min(100) as u8), muted: v["muted"].as_bool() },
            "media" => Action::Media(match v["do"].as_str() {
                Some("play_pause") => Media::PlayPause,
                Some("next") => Media::Next,
                Some("previous") => Media::Previous,
                _ => bail!("\"do\" must be play_pause, next or previous"),
            }),
            "ask_user" => Action::Ask { question: text(v, "question")? },
            "job" => Action::Job(v.clone()),
            "memory" => Action::Memory(match v["do"].as_str() {
                Some("recall") => Memo::Recall(Search { words: v["words"].as_str().unwrap_or_default().into(), from: day(v, "from")?, to: day(v, "to")? }),
                Some("remember") => Memo::Remember { n: v["number"].as_u64(), text: text(v, "text")? },
                Some("forget") => Memo::Forget(match (v["what"].as_str(), v["number"].as_u64()) {
                    (Some("note"), n) => Forget::Note(n.context("\"number\" is missing")?),
                    (Some("request"), n) => Forget::Request(n),
                    (Some("everything"), _) => Forget::Everything,
                    _ => bail!("\"what\" must be note, request or everything"),
                }),
                _ => bail!("\"do\" must be recall, remember or forget"),
            }),
            other => bail!("there is no tool called {other}"),
        })
    }

    fn parse_computer(name: &str, v: &Value) -> Result<Self> {
        let click = |button, times| -> Result<Self> {
            let hold = v["text"].as_str().filter(|t| !t.is_empty()).map(keys::parse).transpose()?.unwrap_or_default();
            Ok(Action::Click { at: point(v, "coordinate")?, button, times, hold })
        };
        let need = |key| point(v, key)?.with_context(|| format!("\"{key}\" is missing"));
        Ok(match name {
            "screenshot" => Action::Screenshot,
            "zoom" => {
                let r: Vec<i32> = v["region"].as_array().context("\"region\" is missing")?.iter().filter_map(|n| n.as_f64().map(|n| n as i32)).collect();
                let [x0, y0, x1, y1] = r[..] else { bail!("\"region\" must hold four numbers") };
                if x1 <= x0 || y1 <= y0 { bail!("\"region\" is empty"); }
                Action::Zoom { area: Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } }
            }
            "left_click" => click(MouseButton::Left, 1)?,
            "double_click" => click(MouseButton::Left, 2)?,
            "triple_click" => click(MouseButton::Left, 3)?,
            "right_click" => click(MouseButton::Right, 1)?,
            "middle_click" => click(MouseButton::Middle, 1)?,
            "left_click_drag" => Action::Drag { from: need("start_coordinate")?, to: need("coordinate")? },
            "mouse_move" => Action::Move { to: need("coordinate")? },
            "left_mouse_down" => Action::Hold { down: true },
            "left_mouse_up" => Action::Hold { down: false },
            "cursor_position" => Action::Pointer,
            "scroll" => {
                let n = v["scroll_amount"].as_i64().unwrap_or(3).clamp(1, 50) as i32;
                let (dx, dy) = match v["scroll_direction"].as_str() { Some("up") => (0, -n), Some("down") => (0, n), Some("left") => (-n, 0), Some("right") => (n, 0), _ => bail!("\"scroll_direction\" is missing") };
                Action::Scroll { at: point(v, "coordinate")?, dx, dy }
            }
            "type" => Action::Type { text: text(v, "text")? },
            "key" => Action::Key { keys: keys::parse(&text(v, "text")?)?, repeat: v["repeat"].as_u64().unwrap_or(1).clamp(1, 100) as u32 },
            "hold_key" => Action::HoldKey { keys: keys::parse(&text(v, "text")?)?, seconds: v["duration"].as_f64().unwrap_or(1.0).clamp(0.0, 20.0) },
            "wait" => Action::Wait { seconds: v["duration"].as_f64().unwrap_or(1.0).clamp(0.0, 20.0) },
            other => bail!("the action {other} is not known"),
        })
    }

    /// Whether the screen can look different afterwards.
    pub fn changes_screen(&self) -> bool {
        !matches!(self, Action::Facts { .. } | Action::Run { .. } | Action::Files(_) | Action::Zoom { .. } | Action::Pointer | Action::Ask { .. } | Action::Sound { .. } | Action::Media(_) | Action::Job(_) | Action::Memory(_))
    }

    /// Where on the screen it happens, for the mark that the controller draws.
    pub fn place(&self) -> Option<(i32, i32)> {
        match self {
            Action::Click { at, .. } | Action::Scroll { at, .. } => *at,
            Action::Move { to } => Some(*to),
            Action::Drag { from, .. } => Some(*from),
            _ => None,
        }
    }
}

/// Name, description and input of our own tools.
pub fn own_tools() -> Vec<(&'static str, &'static str, Value)> {
    let object = |properties: Value, required: &[&str]| json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false });
    vec![
        ("open", "Open a program by name or purpose (\"Firefox\", \"text editor\"), a web address, a page of the Windows settings (\"ms-settings:colors\"), or a file or folder by its full path. It comes up in front on the screen, where the user sees it. Waits until its window is there.",
            object(json!({ "target": { "type": "string" } }), &["target"])),
        ("window", "Bring a window to the front or close it, by its id from the list of windows.",
            object(json!({ "do": { "type": "string", "enum": ["focus", "close"] }, "id": { "type": "integer" } }), &["do", "id"])),
        ("press", "Click a control by its number from the newest list of controls.",
            object(json!({ "number": { "type": "integer" } }), &["number"])),
        ("fill", "Replace the text of a field by its number from the newest list of controls. Set enter to true to press Enter afterwards.",
            object(json!({ "number": { "type": "integer" }, "text": { "type": "string" }, "enter": { "type": "boolean" } }), &["number", "text"])),
        ("read_system", "Exact facts from the system without touching the screen: temperature, free storage, memory, processor load, running programs, uptime. The user sees the figures large on their own screen.",
            object(json!({ "topics": { "type": "array", "items": { "type": "string", "enum": system::TOPICS } } }), &["topics"])),
        ("run", "Run a command in the shell of the computer and read its output. The user sees nothing of it. For finding files, work on many files, figures, logs, git and other work of developers, or when the user asks for a command. \
            Not for what a person would do in a window: opening something, writing a note, searching the web, changing a setting.",
            object(json!({ "command": { "type": "string" } }), &["command"])),
        ("files", "Move, rename, copy or remove files and folders, or make a folder. It never overwrites anything, trash goes to the recycle bin, and undo reverses the last of these steps. \
            Always prefer it to shell commands for this. Full paths, * works in the last part.",
            object(json!({
                "do": { "type": "string", "enum": ["move", "copy", "trash", "new_folder", "undo"] },
                "from": { "type": "array", "items": { "type": "string" } },
                "to": { "type": "string", "description": "The folder to put them into (made when it is missing), or the new full path for a single one" }
            }), &["do"])),
        ("power", "Shut down, restart, put to sleep or lock the computer.",
            object(json!({ "do": { "type": "string", "enum": ["shutdown", "restart", "sleep", "lock"] } }), &["do"])),
        ("sound", "Read or set the loudness of the computer. Without values it only reads.",
            object(json!({ "percent": { "type": "integer" }, "muted": { "type": "boolean" } }), &[])),
        ("media", "Play or pause whatever is playing now, or skip to the next or previous title, out of sight. Only when the window of the player cannot be used: with a window, bring it to the front and press its button there.",
            object(json!({ "do": { "type": "string", "enum": ["play_pause", "next", "previous"] } }), &["do"])),
        ("ask_user", "Ask the user a question that can be answered with yes or no, and wait. For a decision that only they can make.",
            object(json!({ "question": { "type": "string" } }), &["question"])),
        ("job", "Your list for a request that takes many steps: its parts and how far each is, and under found what you will need later and cannot look up at once, such as full paths, names, sums so far, \
            what the user has decided. The user sees the parts. A long conversation goes on in a new one, and then this list and a record of your steps are all you have. Send the whole list each time, \
            in the same reply as your next steps and never alone. A part is done when a result has shown it. Leave this tool out when a few steps are enough.",
            object(json!({
                "parts": { "type": "array", "items": { "type": "object", "properties": { "what": { "type": "string" }, "state": { "type": "string", "enum": ["open", "doing", "done"] } }, "required": ["what", "state"], "additionalProperties": false } },
                "found": { "type": "array", "items": { "type": "string" } }
            }), &["parts"])),
        ("memory", "What you know from before this conversation, and what later ones shall know. It takes no time. \
            recall finds earlier requests on this computer by words, by days or by both, with everything that was done for them: which files, which programs, which commands. Use it when the user speaks \
            of something from before that <memory> does not tell in full, and before you search the disk for it. \
            remember writes a note with which every later conversation begins: one plain sentence that is still clear in a month. Write one when the user asks for it, and by yourself when you had to search for \
            something that you will need again and that stays as it is: where it lies, what the user calls it, how they like it. Nothing that only this request needs, and never passwords, keys or codes. \
            With the number of a note the new one takes its place, for example when a path was wrong. \
            forget deletes a note or an earlier request, or everything, when the user says so or when a note is wrong. After \"forget that\" about something they have just asked for, it is the request, without a number.",
            object(json!({
                "do": { "type": "string", "enum": ["recall", "remember", "forget"] },
                "words": { "type": "string", "description": "For recall: a few words that stand in the request, in the answer or in the name of a file, in any language" },
                "from": { "type": "string", "description": "For recall: the first day, for example 2026-12-28" },
                "to": { "type": "string", "description": "For recall: the last day" },
                "text": { "type": "string", "description": "For remember: the sentence" },
                "what": { "type": "string", "enum": ["note", "request", "everything"], "description": "For forget" },
                "number": { "type": "integer", "description": "The number of a note or of an earlier request" }
            }), &["do"])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computer_calls() {
        let a = Action::parse("left_click", true, &json!({ "coordinate": [10, 20], "text": "ctrl" })).unwrap();
        assert_eq!(a, Action::Click { at: Some((10, 20)), button: MouseButton::Left, times: 1, hold: vec![keys::Key::Ctrl] });
        let a = Action::parse("scroll", true, &json!({ "coordinate": [1, 2], "scroll_direction": "up", "scroll_amount": 4 })).unwrap();
        assert_eq!(a, Action::Scroll { at: Some((1, 2)), dx: 0, dy: -4 });
    }

    #[test]
    fn bad_input_is_an_error_and_not_a_guess() {
        assert!(Action::parse("left_click", true, &json!({ "coordinate": "10,20" })).is_err());
        assert!(Action::parse("left_click_drag", true, &json!({ "coordinate": [1, 2] })).is_err());
        assert!(Action::parse("press", false, &json!({})).is_err());
        assert!(Action::parse("window", false, &json!({ "do": "minimise", "id": 4 })).is_err());
        assert!(Action::parse("format_disk", false, &json!({})).is_err());
        assert!(Action::parse("files", false, &json!({ "do": "move", "from": ["/a"] })).is_err());
        assert!(Action::parse("files", false, &json!({ "do": "trash", "from": [] })).is_err());
        assert_eq!(Action::parse("files", false, &json!({ "do": "undo" })).unwrap(), Action::Files(FileStep::Undo));
        // Nothing is forgotten because something was missing.
        for v in [json!({ "do": "forget" }), json!({ "do": "forget", "what": "all" }), json!({ "do": "forget", "what": "note" }), json!({ "do": "remember", "number": 3 })] { assert!(Action::parse("memory", false, &v).is_err(), "{v}"); }
        assert_eq!(Action::parse("memory", false, &json!({ "do": "forget", "what": "request" })).unwrap(), Action::Memory(Memo::Forget(Forget::Request(None))));
    }
}
