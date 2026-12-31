//! Messages between a controller and a host. See docs/PROTOCOL.md.

use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;
pub const ALPN: &[u8] = b"orion-dive/1";
pub const PAIR_ALPN: &[u8] = b"orion-dive-pair/1";
/// A control message longer than this is refused.
pub const MAX_MESSAGE: usize = 1 << 20;

/// How a device introduces itself. `id` is its public key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card { pub id: String, pub name: String, pub os: String }

/// Small and frequent, sent as datagrams. The one with the highest `n` wins. Coordinates from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Quick {
    /// Controller to host: the user moves the pointer.
    Move { n: u32, x: f32, y: f32 },
    /// Host to controller: the pointer is here now.
    Pointer { n: u32, x: f32, y: f32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ToHost {
    /// `epoch` is the one from the last `Welcome`, `seen` how many messages of it have arrived. The host sends the rest again.
    /// With `look` the user only sees the picture of this computer among others, so nobody else is pushed out for it.
    Hello { v: u32, name: String, os: String, #[serde(default)] epoch: u64, #[serde(default)] seen: u64, #[serde(default, skip_serializing_if = "std::ops::Not::not")] look: bool },
    /// The key stays in the host's memory for this session. It is never stored or logged there.
    Keys { #[serde(default, skip_serializing_if = "Option::is_none")] claude: Option<String>, model: String, effort: String, limit_usd: f64 },
    /// With `early` the host may think but not act until `Go` arrives for the same id.
    Ask { id: u64, text: String, #[serde(default)] early: bool },
    Go { id: u64 },
    /// Withdraws an early request.
    Drop { id: u64 },
    /// With `session` the same kind of step needs no further question until the connection ends.
    Answer { id: u64, yes: bool, #[serde(default)] session: bool },
    /// How freely the model may work from now on.
    Mode { mode: Mode },
    /// The user begins to speak or to type. The host gets ready.
    Soon,
    Stop,
    /// Goes on after the task was paused by somebody's hands.
    Resume,
    View { on: bool, max_w: u32, max_h: u32, fps: u8 },
    /// Newest video frame that arrived.
    Got { n: u32 },
    Input(Input),
    /// Reads or changes what this computer remembers. `n` and `text` belong to a note, `on` to the switch.
    Memory { what: Remember, #[serde(default, skip_serializing_if = "Option::is_none")] n: Option<u64>, #[serde(default, skip_serializing_if = "Option::is_none")] text: Option<String>, #[serde(default, skip_serializing_if = "Option::is_none")] on: Option<bool> },
    #[serde(other)]
    Unknown,
}

/// What somebody wants of the memory of a computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remember { List, Write, Delete, Switch, Clear, #[serde(other)] Unknown }

/// The user's own hands. Coordinates run from 0 to 1 over the host's screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Input {
    Move { x: f32, y: f32 },
    Down { x: f32, y: f32, button: Button },
    Up { x: f32, y: f32, button: Button },
    Scroll { x: f32, y: f32, dx: i32, dy: i32 },
    Text { text: String },
    /// A chord as `dive_host::keys::parse` reads it, for example `ctrl+shift+t`.
    Key { key: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button { Left, Middle, Right }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase { Idle, Looking, Thinking, Acting, Asking, Paused, Done, Failed }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind { Target, Move, Press, Type, Scroll }

/// What the model is doing, drawn by the controller over the picture. Coordinates from 0 to 1.
///
/// `w` and `h` are zero when there is only a point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub kind: MarkKind,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub w: f32,
    #[serde(default)]
    pub h: f32,
    #[serde(default)]
    pub text: String,
}

/// What an action was. The controller turns it into words in its own language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deed { Read, Open, Focus, Close, Press, Fill, Run, Power, Sound, Media, Ask, Look, Click, Drag, Move, Scroll, Type, Key, Wait, MoveFiles, CopyFiles, Trash, NewFolder, UndoFiles }

/// How freely the model may work, from the strictest to the freest. See docs/APPROVALS.md.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode { Look, Careful, #[default] Ask, Auto, Full }

/// What a step does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect { Secret, Pay, Send, Guard, Power, Install, Delete, Change, Look }

/// What it takes to bring back how things were.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Undo { Easy, Hard, Never }

/// A step that waits for a yes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub deed: Deed,
    /// The thing it is about: a button, a file, the question itself for `Deed::Ask`.
    pub name: String,
    /// The exact content of the step: the whole command, the text, the files with their folders.
    pub detail: String,
    /// The title of the window it happens in, or where files go to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub at: String,
    /// Missing for a question that the model asks on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<Undo>,
    /// The whole computer or all of its data are at stake.
    #[serde(default)]
    pub critical: bool,
    /// It goes beyond what the user has asked for.
    #[serde(default)]
    pub unasked: bool,
    /// A sentence on the screen or in a file that has tried to give orders during this request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tricked: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Files>,
    /// Whether a yes for the whole session makes sense.
    #[serde(default)]
    pub session: bool,
}

/// What a step does to files, as the host has found them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Files {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    /// There are more than could be counted in a moment.
    #[serde(default)]
    pub more: bool,
    /// How many existing files would be replaced. These are not counted above.
    #[serde(default)]
    pub replaced: u64,
}

/// What went wrong, for a message in the user's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble { NoKey, KeyRefused, NoCredit, Limit, Busy, Network, Declined, TooLong, Machine, Other }

/// How far a part of a longer request is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stand { #[default] Open, Doing, Done }

/// One part of a longer request, in the words of the model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part { pub what: String, #[serde(default)] pub state: Stand }

/// Whose a note is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By { #[default] User, Orion }

/// A sentence that a computer remembers. `n` is never given to another one, `at` is in milliseconds since 1970.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note { pub n: u64, pub at: u64, pub text: String, pub by: By }

/// Why a note was not written: it holds a password, a key or a code, it is too long, or there is no room for another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoNote { Secret, Long, Full }

/// Why the host has no picture: somebody has to unlock it, the system asks a protected question, or something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blind { Locked, Asks, Other }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ToController {
    /// `epoch` stays the same as long as the host still knows what it has told.
    Welcome { v: u32, name: String, os: String, w: u32, h: u32, #[serde(default)] view_only: bool, #[serde(default)] epoch: u64 },
    /// Request `id` has arrived and is certain. Without this the controller sends it again after a break.
    Heard { id: u64 },
    /// `id` is the request that is being carried out, 0 for none.
    State { #[serde(default)] id: u64, phase: Phase },
    /// Request `id` came while `into` was running and was given to it.
    Taken { id: u64, into: u64 },
    /// A piece of the answer. `end` closes one utterance, more can follow for the same request.
    Say { id: u64, text: String, end: bool },
    Mark(Mark),
    /// Nothing comes after picture `n`, until there is one again.
    Blind { n: u32, why: Blind },
    /// `refused` when the step was not allowed and so did not happen.
    Did { id: u64, deed: Deed, name: String, detail: String, ok: bool, #[serde(default, skip_serializing_if = "std::ops::Not::not")] refused: bool },
    Value { label: String, number: f64, unit: String, part: Option<f32> },
    Confirm { id: u64, #[serde(flatten)] question: Question },
    /// The question is over, by an answer or because the task ended.
    Settled { id: u64, yes: bool },
    Cost { usd_task: f64, usd_total: f64, limit_usd: f64 },
    /// The parts of a longer request, always all of them. None when it is over.
    Job { id: u64, parts: Vec<Part> },
    Trouble { id: u64, what: Trouble, detail: String },
    /// What this computer remembers: whether it does, its notes, how many requests its diary has and the time of the oldest one.
    Memory { on: bool, notes: Vec<Note>, requests: u64, #[serde(default, skip_serializing_if = "Option::is_none")] since: Option<u64>, #[serde(default, skip_serializing_if = "Option::is_none")] refused: Option<NoNote> },
    /// All of that is gone, because this device wanted it. So its own list of earlier requests goes as well.
    Forgotten,
    #[serde(other)]
    Unknown,
}

impl ToController {
    /// Whether the message counts for `seen` and is sent again after a break. An old mark would point at the wrong place, pictures begin anew, and the
    /// state of the memory is asked for again.
    pub fn lasts(&self) -> bool { !matches!(self, ToController::Welcome { .. } | ToController::Mark(_) | ToController::Blind { .. } | ToController::Memory { .. }) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_messages_and_fields_do_not_break_older_versions() {
        let m: ToHost = serde_json::from_str(r#"{"t":"teleport","x":1}"#).unwrap();
        assert_eq!(m, ToHost::Unknown);
        let m: ToHost = serde_json::from_str(r#"{"t":"ask","id":4,"text":"hi","mood":"good"}"#).unwrap();
        assert_eq!(m, ToHost::Ask { id: 4, text: "hi".into(), early: false });
        let m: ToHost = serde_json::from_str(r#"{"t":"memory","what":"dream"}"#).unwrap();
        assert_eq!(m, ToHost::Memory { what: Remember::Unknown, n: None, text: None, on: None });
    }

    #[test]
    fn a_question_is_flat_and_short() {
        let question = Question { deed: Deed::Run, name: String::new(), detail: "rm a".into(), at: String::new(), effect: Some(Effect::Delete), undo: Some(Undo::Never), critical: false, unasked: false, tricked: None, files: None, session: false };
        let v = serde_json::to_value(ToController::Confirm { id: 3, question: question.clone() }).unwrap();
        assert_eq!((v["t"].as_str(), v["deed"].as_str(), v["effect"].as_str(), v["undo"].as_str(), v.get("files")), (Some("confirm"), Some("run"), Some("delete"), Some("never"), None));
        assert_eq!(serde_json::from_value::<ToController>(v).unwrap(), ToController::Confirm { id: 3, question });
        assert!(Mode::Look < Mode::Careful && Mode::Ask < Mode::Auto && Mode::Auto < Mode::Full);
    }

    #[test]
    fn hands_are_flat() {
        let m = ToHost::Input(Input::Down { x: 0.5, y: 0.25, button: Button::Left });
        assert_eq!(serde_json::to_string(&m).unwrap(), r#"{"t":"input","kind":"down","x":0.5,"y":0.25,"button":"left"}"#);
    }
}
