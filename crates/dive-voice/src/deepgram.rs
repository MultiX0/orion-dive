//! Deepgram: Flux for listening and for the voice, Aura for whoever has chosen one of its voices.

use serde::Deserialize;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use crate::{Settings, Trouble, VoiceName, ear::RATE, net::{self, Fault, Request}, provider::{Bytes, Ending, Heard, Listener, Sound, Speaker, VOICE_RATE, bytes, language}};

/// The name without a version is still served without Arabic.
const LISTENS: &str = "flux-general-multi-v1.5";
const VOICE: &str = "flux-sienna-en";
/// Aura takes no more than 20 of these in a minute.
const FLUSHES: usize = 10;

fn json(value: Value) -> Message { Message::Text(value.to_string().into()) }
fn headers(key: &str) -> Vec<(&'static str, String)> { vec![("authorization", format!("Token {}", key.trim()))] }

fn fault(code: &str, description: &str) -> Fault {
    let text = format!("{code} {description}").to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    let what = if has(&["credit", "balance", "payment"]) { Trouble::NoCredit } else if has(&["auth", "credentials", "permission"]) { Trouble::KeyRefused }
        else if has(&["rate", "too many", "concurren", "internal", "unavailable"]) { Trouble::Busy } else if has(&["timeout", "net-", "limit"]) { Trouble::Network } else { Trouble::Other };
    Fault::new(what, format!("{code} {description}").trim())
}

pub struct Listening {
    key: String,
    language: Option<String>,
    ending: Ending,
}

#[derive(Deserialize)]
struct News {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    event: String,
    #[serde(default)]
    transcript: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    description: String,
}

impl Listening {
    pub fn new(settings: &Settings, ending: Ending) -> Self { Self { key: settings.key.clone(), language: language(settings).map(str::to_owned), ending } }
}

impl Listener for Listening {
    fn request(&self) -> Request {
        let mut path = format!("/v2/listen?model={LISTENS}&encoding=linear16&sample_rate={RATE}");
        path += match self.ending { Ending::Provider => "&eot_threshold=0.7&eager_eot_threshold=0.5&eot_timeout_ms=5000", Ending::Button => "&eot_threshold=1.0&eot_timeout_ms=60000" };
        if let Some(language) = &self.language { path += &format!("&language_hint={language}"); }
        Request::new(path, headers(&self.key))
    }

    fn hello(&mut self) -> Vec<Message> { Vec::new() }
    fn audio(&mut self, sound: &[i16]) -> Message { Message::Binary(bytes(sound).into()) }
    fn piece(&self) -> usize { RATE * 8 / 100 }
    fn finish(&mut self) -> Message { json(json!({ "type": "ForceEndTurn" })) }
    fn idle(&self) -> Option<Message> { Some(Message::Binary(vec![0; RATE * 16 / 100].into())) }
    fn bye(&self) -> Option<Message> { Some(json(json!({ "type": "CloseStream" }))) }

    fn read(&mut self, message: Message) -> Vec<Heard> {
        let Message::Text(text) = message else { return Vec::new() };
        let Ok(news) = serde_json::from_str::<News>(&text) else { return Vec::new() };
        let said = news.transcript.trim().to_owned();
        vec![match (news.kind.as_str(), news.event.as_str()) {
            ("TurnInfo", "StartOfTurn" | "Update") => Heard::Draft { text: said, settled: 0, user: true },
            ("TurnInfo", "EagerEndOfTurn") => Heard::Eager(said),
            ("TurnInfo", "TurnResumed") => Heard::Resumed,
            ("TurnInfo", "EndOfTurn") => Heard::Done { text: said, user: true },
            ("Warning", _) if news.code.contains("NO_ACTIVE_TURN") => Heard::Nothing,
            ("Warning" | "ConfigureFailure", _) => Heard::Warning(fault(&news.code, &news.description)),
            ("Error", _) => Heard::Fault(fault(&news.code, &news.description)),
            _ => return Vec::new(),
        }]
    }
}

pub struct Speaking {
    settings: Settings,
    aura: bool,
    bytes: Bytes,
    /// Sentences since the last flush, and how many each of the flushes that are not answered yet stands for.
    waiting: usize,
    flushed: std::collections::VecDeque<usize>,
    flushes: usize,
}

impl Speaking {
    pub fn new(settings: &Settings) -> Self {
        Self { aura: settings.voice.starts_with("aura"), settings: settings.clone(), bytes: Bytes::default(), waiting: 0, flushed: Default::default(), flushes: 0 }
    }

    fn flush(&mut self) -> Message {
        self.flushed.push_back(std::mem::take(&mut self.waiting));
        self.flushes += 1;
        json(json!({ "type": "Flush" }))
    }
}

impl Speaker for Speaking {
    fn request(&self) -> Request {
        let voice = if self.settings.voice.is_empty() { VOICE } else { &self.settings.voice };
        Request::new(format!("/{}/speak?model={voice}&encoding=linear16&sample_rate={VOICE_RATE}", if self.aura { "v1" } else { "v2" }), headers(&self.settings.key))
    }

    fn begin(&mut self) -> Vec<Message> { (self.bytes, self.waiting, self.flushes) = (Bytes::default(), 0, 0); self.flushed.clear(); Vec::new() }

    fn sentence(&mut self, text: &str) -> Result<Vec<Message>, Fault> {
        if text.chars().any(|c| matches!(c, '\u{600}'..='\u{6ff}' | '\u{590}'..='\u{5ff}')) { return Err(Fault::new(Trouble::Other, "Deepgram has no voice for this language")); }
        self.waiting += 1;
        let mut messages = vec![json(json!({ "type": "Speak", "text": format!("{text} ") }))];
        if !self.aura || self.flushes < FLUSHES { messages.push(self.flush()); }
        Ok(messages)
    }

    fn end(&mut self) -> Vec<Message> { if self.waiting > 0 { vec![self.flush()] } else { Vec::new() } }
    fn by_sentence(&self) -> bool { true }

    fn read(&mut self, message: Message) -> Vec<Sound> {
        let text = match message { Message::Binary(data) => { let s = self.bytes.samples(&data); return if s.is_empty() { Vec::new() } else { vec![Sound::Audio(s)] }; } Message::Text(text) => text, _ => return Vec::new() };
        let Ok(news) = serde_json::from_str::<News>(&text) else { return Vec::new() };
        match (news.kind.as_str(), self.aura) {
            ("SpeechMetadata", false) | ("Flushed", true) => self.flushed.pop_front().map(Sound::Sentences).into_iter().collect(),
            ("Error", _) => vec![Sound::Fault(fault(&news.code, &news.description))],
            _ => Vec::new(),
        }
    }
}

pub async fn check(base: &str, key: &str) -> Result<(), Fault> { net::get(base, &Request::new("/v1/projects", headers(key))).await.map(|_| ()) }

pub async fn voices(base: &str, key: &str) -> Result<Vec<VoiceName>, Fault> {
    let list = net::get(base, &Request::new("/v1/models", headers(key))).await?;
    Ok(list["tts"].as_array().into_iter().flatten().filter_map(|v| {
        let id = v["canonical_name"].as_str()?;
        let name = v["metadata"]["display_name"].as_str().or(v["name"].as_str()).unwrap_or(id);
        Some(VoiceName { id: id.to_owned(), name: name.to_owned(), languages: v["languages"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(str::to_owned)).collect() })
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speaking(voice: &str) -> Speaking { Speaking::new(&Settings { voice: voice.into(), ..crate::tests::settings(crate::Provider::Deepgram) }) }

    #[test]
    fn a_language_without_a_voice_is_refused_and_not_mumbled() {
        assert_eq!(speaking("").sentence("مرحبا.").unwrap_err().what, Trouble::Other);
        assert_eq!(speaking("").sentence("Hello.").unwrap().len(), 2);
    }

    #[test]
    fn many_sentences_do_not_flush_aura_too_often() {
        let mut s = speaking("aura-2-thalia-en");
        assert!(s.request().path.starts_with("/v1/speak"));
        s.begin();
        let mut sent: Vec<Message> = (0..25).flat_map(|_| s.sentence("One.").unwrap()).collect();
        sent.extend(s.end());
        let flushes = sent.iter().filter(|m| m.to_text().unwrap().contains("Flush")).count();
        assert_eq!(flushes, FLUSHES + 1);
        let done: usize = (0..flushes).flat_map(|n| s.read(json(json!({ "type": "Flushed", "sequence_id": n })))).map(|x| match x { Sound::Sentences(n) => n, _ => 0 }).sum();
        assert_eq!(done, 25);
    }
}
