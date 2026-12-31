//! What every provider can say and has to understand. A provider only translates messages: connections, sound, turns and
//! repeated attempts are the same for all of them.

use tokio_tungstenite::tungstenite::Message;

use crate::{Event, Provider, Settings, Trouble, VoiceName, deepgram, eleven, fish, net::{Fault, Request}, openai};

/// All voices are asked for sound at this rate.
pub const VOICE_RATE: u32 = 24000;

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// The sentence so far. Its first `settled` characters stay. `user` is false while the provider takes the voice for
    /// a noise or for somebody else in the room.
    Draft { text: String, settled: usize, user: bool },
    Eager(String),
    Resumed,
    Done { text: String, user: bool },
    /// It was told to end a sentence, but there is none.
    Nothing,
    /// The connection stays usable after this.
    Warning(Fault),
    /// It does not after this.
    Fault(Fault),
}

/// Who finds the end of a sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The provider, from the sound and the words.
    Provider,
    /// The button.
    Button,
}

pub trait Listener: Send {
    fn request(&self) -> Request;
    fn hello(&mut self) -> Vec<Message>;
    /// Rate of the sound that `audio` wants.
    fn rate(&self) -> u32 { crate::ear::RATE as u32 }
    fn audio(&mut self, sound: &[i16]) -> Message;
    /// Samples at 16 kHz that are sent together.
    fn piece(&self) -> usize { crate::ear::RATE / 50 }
    /// The sentence is over. Everything that was said is with the provider.
    fn finish(&mut self) -> Message;
    /// Sent when there was nothing else to send for a while.
    fn idle(&self) -> Option<Message> { None }
    /// What the computer has said.
    fn said(&mut self, _text: &str) -> Option<Message> { None }
    /// A clean goodbye.
    fn bye(&self) -> Option<Message> { None }
    /// False when the silence after a sentence has to be noticed here.
    fn finds_the_end(&self) -> bool { true }
    fn read(&mut self, message: Message) -> Vec<Heard>;
    fn closed(&self, code: u16, reason: &str) -> Fault { closed(code, reason) }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    Audio(Vec<i16>),
    /// A word begins so many seconds after the start of the answer's sound.
    Word(String, f64),
    /// The sound of the oldest so many open sentences is complete.
    Sentences(usize),
    /// All of it is.
    Done,
    /// Has to be sent now.
    Send(Message),
    Fault(Fault),
}

pub trait Speaker: Send {
    fn request(&self) -> Request;
    fn hello(&mut self) -> Vec<Message> { Vec::new() }
    /// A new answer begins.
    fn begin(&mut self) -> Vec<Message> { Vec::new() }
    /// A fault here is only about this sentence.
    fn sentence(&mut self, text: &str) -> Result<Vec<Message>, Fault>;
    /// The answer is complete.
    fn end(&mut self) -> Vec<Message>;
    /// The provider ends sentences and not answers, so `Sound::Done` never comes.
    fn by_sentence(&self) -> bool { false }
    fn idle(&self) -> Option<Message> { None }
    fn read(&mut self, message: Message) -> Vec<Sound>;
    fn closed(&self, code: u16, reason: &str) -> Fault { closed(code, reason) }
    /// Whether the plain way to the same voice is worth a try after this refusal.
    fn plainer(&self, _refusal: &Fault) -> bool { false }
}

fn closed(code: u16, reason: &str) -> Fault {
    let what = match code { 1008 | 4001 | 4003 => Trouble::KeyRefused, 1012 | 1013 => Trouble::Busy, _ => Trouble::Network };
    Fault::new(what, format!("the provider closed the connection ({code}) {reason}").trim_end())
}

/// For the user. Some providers repeat a refused key in their answer.
pub fn trouble(fault: &Fault, settings: &Settings) -> Event {
    let key = settings.key.trim();
    Event::Trouble { place: "voice", what: fault.what, detail: if key.is_empty() { fault.detail.clone() } else { fault.detail.replace(key, "***") } }
}

pub fn base(settings: &Settings) -> String { settings.base_url.clone().unwrap_or_else(|| home(settings.provider).to_owned()) }

fn home(provider: Provider) -> &'static str {
    match provider {
        Provider::Fish => "https://api.fish.audio",
        Provider::ElevenLabs => "https://api.elevenlabs.io",
        Provider::Deepgram => "https://api.deepgram.com",
        Provider::OpenAi => "https://api.openai.com",
    }
}

pub fn listener(settings: &Settings, ending: Ending) -> Box<dyn Listener> {
    match settings.provider {
        Provider::Fish => Box::new(fish::Listening::new(settings, ending)),
        Provider::ElevenLabs => Box::new(eleven::Listening::new(settings, ending)),
        Provider::Deepgram => Box::new(deepgram::Listening::new(settings, ending)),
        Provider::OpenAi => Box::new(openai::Listening::new(settings)),
    }
}

/// `plain` leaves out what not every key and server can do.
pub fn speaker(settings: &Settings, plain: bool) -> Box<dyn Speaker> {
    match settings.provider {
        Provider::Fish => Box::new(fish::Speaking::new(settings, !plain)),
        Provider::ElevenLabs => Box::new(eleven::Speaking::new(settings)),
        Provider::Deepgram => Box::new(deepgram::Speaking::new(settings)),
        Provider::OpenAi => Box::new(openai::Speaking::new(settings)),
    }
}

pub async fn check(provider: Provider, key: &str, base_url: Option<&str>) -> Result<(), Fault> {
    if key.trim().is_empty() { return Err(Fault::new(Trouble::NoKey, "no key")); }
    let base = base_url.unwrap_or(home(provider));
    match provider {
        Provider::Fish => fish::check(base, key).await,
        Provider::ElevenLabs => eleven::check(base, key).await,
        Provider::Deepgram => deepgram::check(base, key).await,
        Provider::OpenAi => openai::check(base, key).await,
    }
}

pub async fn voices(provider: Provider, key: &str, base_url: Option<&str>) -> Result<Vec<VoiceName>, Fault> {
    if key.trim().is_empty() { return Err(Fault::new(Trouble::NoKey, "no key")); }
    let base = base_url.unwrap_or(home(provider));
    match provider {
        Provider::Fish => fish::voices(base, key).await,
        Provider::ElevenLabs => eleven::voices(base, key).await,
        Provider::Deepgram => deepgram::voices(base, key).await,
        Provider::OpenAi => Ok(openai::voices()),
    }
}

/// Samples from little endian bytes. A piece may end in the middle of a sample.
#[derive(Default)]
pub struct Bytes(Option<u8>);

impl Bytes {
    pub fn samples(&mut self, bytes: &[u8]) -> Vec<i16> {
        let mut all = Vec::with_capacity(bytes.len() + 1);
        all.extend(self.0.take());
        all.extend_from_slice(bytes);
        if all.len() % 2 == 1 { self.0 = all.pop(); }
        all.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
    }
}

pub fn bytes(sound: &[i16]) -> Vec<u8> { sound.iter().flat_map(|s| s.to_le_bytes()).collect() }

/// `en` for `en-US`, nothing for `auto`.
pub fn language(settings: &Settings) -> Option<&str> { settings.language.split(['-', '_']).next().map(str::trim).filter(|l| !l.is_empty() && *l != "auto") }

/// Characters that `text` keeps from its settled part.
pub fn settled(text: &str, settled: &str) -> usize { text.chars().zip(settled.chars()).take_while(|(a, b)| a == b).count() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_may_be_split_between_two_messages() {
        let mut b = Bytes::default();
        assert_eq!(b.samples(&[1, 0, 2]), [1]);
        assert!(b.samples(&[]).is_empty());
        assert_eq!(b.samples(&[1, 3, 0]), [258, 3]);
        assert_eq!(bytes(&[258, -1]), [2, 1, 255, 255]);
    }

    #[test]
    fn settled_characters_are_counted_only_where_the_texts_agree() {
        assert_eq!(settled("افتح المتصفح", "افتح "), 5);
        assert_eq!(settled("open the", "open a"), 5);
        assert_eq!(settled("open", "open the door"), 4);
    }
}
