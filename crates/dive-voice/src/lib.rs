//! Listening and speaking. The provider is the user's choice, the rest of the program does not notice which one it is.

mod deepgram;
mod ear;
mod eleven;
mod fish;
mod listen;
pub mod memory;
mod net;
mod openai;
mod pace;
mod provider;
mod resample;
pub mod sound;
mod speak;
mod stage;
mod text;

use std::fmt;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::{runtime::Handle, sync::mpsc::{UnboundedSender, unbounded_channel}};

pub use net::Fault;
pub use text::plain;
use stage::Stage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider { #[default] Fish, ElevenLabs, Deepgram, OpenAi }

#[derive(Clone)]
pub struct Settings {
    pub provider: Provider,
    pub key: String,
    /// The provider's id of the voice. Empty for its usual one.
    pub voice: String,
    /// `auto`, or a language code such as `ar`.
    pub language: String,
    pub speak: bool,
    /// Name of the microphone and the speaker. Empty for the system's own choice.
    pub input: String,
    pub output: String,
    /// Another address for the provider, for tests. Without TLS only on this computer.
    pub base_url: Option<String>,
}

impl fmt::Debug for Settings {
    /// Without the key.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { provider, voice, language, speak, input, output, base_url, .. } = self;
        f.debug_struct("Settings").field("provider", provider).field("voice", voice).field("language", language).field("speak", speak).field("input", input).field("output", output).field("base_url", base_url).finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble { NoKey, KeyRefused, NoCredit, Busy, Network, NoPermission, NoDevice, Other }

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The microphone is open and the provider listens, or no longer.
    Listening(bool),
    /// The user began or stopped to speak.
    Speech(bool),
    /// The sentence so far. Its first `settled` characters will not change.
    Heard { turn: u64, text: String, settled: usize },
    /// The sentence is probably over.
    Probably { turn: u64, text: String },
    /// It was not. The user goes on.
    Resumed { turn: u64 },
    /// The sentence is over. Empty when there was nothing in it.
    Finished { turn: u64, text: String },
    /// The sentence is over, and it was not the user who spoke: the microphone has heard the computer's own voice.
    Own { turn: u64, text: String },
    /// Loudness from 0 to 1, about 30 times a second while one of them is active.
    Level { microphone: f32, voice: f32 },
    /// The voice has reached this many characters of the answer.
    Spoken { id: u64, characters: usize },
    /// The voice is done with the answer, or was stopped. After a noise it goes on, and nothing is told.
    Silent { id: u64 },
    Trouble { place: &'static str, what: Trouble, detail: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VoiceName { pub id: String, pub name: String, pub languages: Vec<String> }

/// The microphone, the voice and the connections to the provider. Dropping it ends them all.
pub struct Voice {
    listen: UnboundedSender<listen::Order>,
    speak: UnboundedSender<speak::Order>,
    stage: Stage,
}

impl Voice {
    /// Opens nothing yet. Must be called inside a tokio runtime.
    pub fn start(settings: Settings, out: UnboundedSender<Event>) -> Result<Self> { Self::start_with(settings, out, Box::new(sound::System::default())) }

    /// The same with other devices, for tests and for systems that have their own.
    pub fn start_with(settings: Settings, out: UnboundedSender<Event>, devices: Box<dyn sound::Devices>) -> Result<Self> {
        let runtime = Handle::try_current().context("the voice needs a tokio runtime")?;
        let ((listen, heard), (speak, said)) = (unbounded_channel(), unbounded_channel());
        let stage = Stage::start(devices, (settings.input.clone(), settings.output.clone()), out.clone(), listen.clone(), speak.clone())?;
        runtime.spawn(listen::Listening::new(settings.clone(), out.clone(), stage.clone(), speak.downgrade(), heard).run());
        runtime.spawn(speak::Speaking::new(settings, out, stage.clone(), listen.clone(), said).run());
        Ok(Self { listen, speak, stage })
    }

    /// Takes over new settings without losing what is being said.
    pub fn change(&self, settings: Settings) {
        self.stage.tell(stage::Order::Names(settings.input.clone(), settings.output.clone()));
        let _ = self.speak.send(speak::Order::Change(settings.clone()));
        let _ = self.listen.send(listen::Order::Change(settings));
    }

    /// Open microphone, the provider finds the end of each sentence.
    pub fn listen(&self, on: bool) { let _ = self.listen.send(listen::Order::Listen(on)); }

    /// Push to talk. The sentence ends when the button is released.
    pub fn talk(&self, down: bool) {
        if down { self.hush(); let _ = self.speak.send(speak::Order::Soon); }
        let _ = self.listen.send(listen::Order::Talk(down));
    }

    /// Adds a piece to the spoken answer `id`. The voice starts with the first complete sentence.
    pub fn say(&self, id: u64, piece: &str, end: bool) { let _ = self.speak.send(speak::Order::Say { id, piece: piece.to_owned(), end }); }

    /// Stops the voice at once.
    pub fn hush(&self) { let round = self.stage.hush(); let _ = self.speak.send(speak::Order::Hush(round)); }
}

impl Drop for Voice { fn drop(&mut self) { self.stage.hush(); self.stage.tell(stage::Order::Stop); } }

/// Asks the provider whether the key is good, without cost.
pub async fn check(provider: Provider, key: &str, base_url: Option<&str>) -> Result<(), Trouble> { provider::check(provider, key, base_url).await.map_err(|f| f.what) }

pub async fn voices(provider: Provider, key: &str, base_url: Option<&str>) -> Result<Vec<VoiceName>, Trouble> { provider::voices(provider, key, base_url).await.map_err(|f| f.what) }

#[cfg(test)]
mod tests {
    use super::*;

    pub fn settings(provider: Provider) -> Settings {
        Settings { provider, key: "key".into(), voice: String::new(), language: "auto".into(), speak: true, input: String::new(), output: String::new(), base_url: None }
    }

    #[test]
    fn a_key_is_not_printed() { assert!(!format!("{:?}", Settings { key: "sk-secret".into(), ..settings(Provider::Fish) }).contains("secret")); }
}
