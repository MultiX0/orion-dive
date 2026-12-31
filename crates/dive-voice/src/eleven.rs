//! ElevenLabs: JSON over WebSocket, sound as base64.

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use futures_util::future::BoxFuture;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use crate::{Settings, Trouble, VoiceName, ear::RATE, net::{self, Fault, Request}, provider::{Bytes, Ending, Heard, Listener, Sound, Speaker, VOICE_RATE, bytes, language}};

/// The only model of theirs that says early that a sentence is probably over.
const LISTENS: &str = "scribe_v3_live";
/// Fast, and speaks Arabic.
const SPEAKS: &str = "eleven_flash_v2_5";
/// Stands in the address until the account was asked for a voice. Their own default voices end with the year 2026.
const ANY: &str = "{voice}";

fn json(value: Value) -> Message { Message::Text(value.to_string().into()) }
fn headers(key: &str) -> Vec<(&'static str, String)> { vec![("xi-api-key", key.to_owned())] }

pub struct Listening {
    key: String,
    language: Option<String>,
    ending: Ending,
}

#[derive(Deserialize)]
struct News {
    message_type: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    error: String,
}

impl Listening {
    pub fn new(settings: &Settings, ending: Ending) -> Self { Self { key: settings.key.clone(), language: language(settings).map(str::to_owned), ending } }

    fn chunk(sound: &[i16], commit: bool) -> Message {
        json(json!({ "message_type": "input_audio_chunk", "audio_base_64": BASE64.encode(bytes(sound)), "commit": commit, "sample_rate": RATE }))
    }
}

impl Listener for Listening {
    fn request(&self) -> Request {
        let mut path = format!("/v1/speech-to-text/realtime?model_id={LISTENS}&audio_format=pcm_{RATE}");
        path += match self.ending {
            Ending::Provider => "&commit_strategy=turn_prediction&end_of_turn_threshold=0.85&eager_end_of_turn_threshold=0.6&end_of_turn_silence_ms=400&vad_silence_threshold_secs=2.5",
            Ending::Button => "&commit_strategy=manual",
        };
        if let Some(language) = &self.language { path += &format!("&language_code={language}"); }
        Request::new(path, headers(&self.key))
    }

    fn hello(&mut self) -> Vec<Message> { Vec::new() }
    fn audio(&mut self, sound: &[i16]) -> Message { Self::chunk(sound, false) }
    fn piece(&self) -> usize { RATE / 10 }
    fn finish(&mut self) -> Message { Self::chunk(&[], true) }
    fn idle(&self) -> Option<Message> { Some(Self::chunk(&[0; RATE / 10], false)) }

    fn read(&mut self, message: Message) -> Vec<Heard> {
        let Message::Text(text) = message else { return Vec::new() };
        let Ok(news) = serde_json::from_str::<News>(&text) else { return Vec::new() };
        let said = news.text.trim().to_owned();
        let fault = |what| Fault::new(what, format!("{} {}", news.message_type, news.error).trim());
        vec![match news.message_type.as_str() {
            "partial_transcript" => Heard::Draft { text: said, settled: 0, user: true },
            "eager_end_of_turn" => Heard::Eager(said),
            "turn_resumed" => Heard::Resumed,
            "committed_transcript" => Heard::Done { text: said, user: true },
            "commit_throttled" | "warning" => Heard::Warning(fault(Trouble::Other)),
            "auth_error" => Heard::Fault(fault(Trouble::KeyRefused)),
            "quota_exceeded" => Heard::Fault(fault(Trouble::NoCredit)),
            "rate_limited" | "queue_overflow" | "resource_exhausted" | "transcriber_error" | "error" => Heard::Fault(fault(Trouble::Busy)),
            "session_time_limit_exceeded" | "insufficient_audio_activity" => Heard::Fault(fault(Trouble::Network)),
            "invalid_request" | "input_error" | "chunk_size_exceeded" | "unaccepted_terms" => Heard::Fault(fault(Trouble::Other)),
            _ => return Vec::new(),
        }]
    }
}

pub struct Speaking {
    settings: Settings,
    /// Every answer is a context of its own on the same connection.
    context: u64,
    open: bool,
    bytes: Bytes,
    samples: usize,
    /// The beginning of a word whose end is in the next message.
    word: Option<(String, f64)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Said {
    audio: Option<String>,
    alignment: Option<Alignment>,
    #[serde(default)]
    is_final: Option<bool>,
    context_id: Option<String>,
    error: Option<String>,
    message: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Alignment { chars: Vec<String>, char_start_times_ms: Vec<f64> }

impl Speaking {
    pub fn new(settings: &Settings) -> Self { Self { settings: settings.clone(), context: 0, open: false, bytes: Bytes::default(), samples: 0, word: None } }

    fn words(&mut self, alignment: Alignment) -> Vec<Sound> {
        // The times start again with every message.
        let from = self.samples as f64 / VOICE_RATE as f64;
        let mut out = Vec::new();
        for (c, ms) in alignment.chars.iter().zip(alignment.char_start_times_ms) {
            if c.trim().is_empty() { out.extend(self.word.take().map(|(w, at)| Sound::Word(w, at))); }
            else { self.word.get_or_insert_with(|| (String::new(), from + ms / 1000.0)).0 += c; }
        }
        out
    }
}

impl Speaker for Speaking {
    fn request(&self) -> Request {
        let voice = if self.settings.voice.is_empty() { ANY } else { &self.settings.voice };
        let path = format!("/v1/text-to-speech/{voice}/multi-stream-input?model_id={SPEAKS}&output_format=pcm_{VOICE_RATE}&inactivity_timeout=180&sync_alignment=true&auto_mode=true");
        Request { before: self.settings.voice.is_empty().then_some(any_voice), ..Request::new(path, headers(&self.settings.key)) }
    }

    fn begin(&mut self) -> Vec<Message> {
        self.context += 1;
        (self.open, self.bytes, self.samples, self.word) = (true, Bytes::default(), 0, None);
        vec![json(json!({ "text": " ", "context_id": self.context.to_string() }))]
    }

    fn sentence(&mut self, text: &str) -> Result<Vec<Message>, Fault> { Ok(vec![json(json!({ "text": format!("{text} "), "context_id": self.context.to_string(), "flush": true }))]) }
    fn end(&mut self) -> Vec<Message> { self.open = false; vec![json(json!({ "context_id": self.context.to_string(), "close_context": true }))] }
    fn idle(&self) -> Option<Message> { self.open.then(|| json(json!({ "text": "", "context_id": self.context.to_string() }))) }

    fn read(&mut self, message: Message) -> Vec<Sound> {
        let Message::Text(text) = message else { return Vec::new() };
        let Ok(said) = serde_json::from_str::<Said>(&text) else { return Vec::new() };
        if let Some(why) = said.error { let more = said.message.unwrap_or_default(); return vec![Sound::Fault(net::refused(0, &format!("{why} {more}"), None))]; }
        if said.context_id.is_some_and(|c| c != self.context.to_string()) { return Vec::new(); }
        let mut out = said.alignment.map(|a| self.words(a)).unwrap_or_default();
        let samples = self.bytes.samples(&said.audio.and_then(|a| BASE64.decode(a).ok()).unwrap_or_default());
        self.samples += samples.len();
        if !samples.is_empty() { out.push(Sound::Audio(samples)); }
        if said.is_final == Some(true) { out.extend(self.word.take().map(|(w, at)| Sound::Word(w, at))); out.push(Sound::Done); }
        out
    }
}

/// Without a choice of the user it is the first voice of the account.
fn any_voice(base: String, request: Request) -> BoxFuture<'static, Result<Request, Fault>> {
    Box::pin(async move {
        let list = net::get(&base, &Request::new("/v2/voices?page_size=10", request.headers.clone())).await?;
        let voice = list["voices"][0]["voice_id"].as_str().ok_or_else(|| Fault::new(Trouble::Other, "the ElevenLabs account has no voice yet, choose one there"))?;
        Ok(Request { path: request.path.replace(ANY, voice), before: None, ..request })
    })
}

pub async fn check(base: &str, key: &str) -> Result<(), Fault> {
    let plan = match net::get(base, &Request::new("/v1/user/subscription", headers(key))).await {
        // A key may be good for speech only, and then it may not look at the account.
        Err(fault) if fault.detail.contains("missing_permissions") => return Ok(()),
        plan => plan?,
    };
    let number = |name: &str| plan[name].as_f64();
    let empty = number("character_count").zip(number("character_limit")).is_some_and(|(used, limit)| used >= limit) && plan["can_extend_character_limit"].as_bool() != Some(true);
    if empty { Err(Fault::new(Trouble::NoCredit, "all characters of this month are used")) } else { Ok(()) }
}

pub async fn voices(base: &str, key: &str) -> Result<Vec<VoiceName>, Fault> {
    let (mut all, mut next) = (Vec::new(), String::new());
    for _ in 0..10 {
        let page = net::get(base, &Request::new(format!("/v2/voices?page_size=100{next}"), headers(key))).await?;
        for v in page["voices"].as_array().into_iter().flatten() {
            let Some(id) = v["voice_id"].as_str() else { continue };
            let mut languages: Vec<String> = v["verified_languages"].as_array().into_iter().flatten().chain([&v["labels"]]).filter_map(|l| l["language"].as_str()).map(str::to_owned).collect();
            languages.sort();
            languages.dedup();
            all.push(VoiceName { id: id.to_owned(), name: v["name"].as_str().unwrap_or(id).to_owned(), languages });
        }
        match page["next_page_token"].as_str() { Some(token) if page["has_more"] == true => next = format!("&next_page_token={token}"), _ => break }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings { crate::tests::settings(crate::Provider::ElevenLabs) }

    #[test]
    fn a_word_that_is_split_between_messages_keeps_its_beginning() {
        let mut s = Speaking::new(&settings());
        s.begin();
        let sound = BASE64.encode(vec![0u8; VOICE_RATE as usize]);
        let part = |chars: &[&str], times: &[u32], last: bool| json(json!({ "audio": sound, "alignment": { "chars": chars, "charStartTimesMs": times, "charDurationsMs": times }, "contextId": "1", "isFinal": last }));
        assert_eq!(s.read(part(&["I", "t", " ", "i"], &[0, 50, 100, 300], false))[..1], [Sound::Word("It".into(), 0.0)]);
        let rest = s.read(part(&["s", " ", "o", "k"], &[0, 100, 200, 250], true));
        assert_eq!((&rest[0], &rest[2], &rest[3]), (&Sound::Word("is".into(), 0.3), &Sound::Word("ok".into(), 0.7), &Sound::Done));
        assert!(s.read(json(json!({ "audio": sound, "contextId": "7" }))).is_empty(), "an answer that was given up");
    }

    #[test]
    fn faults_get_the_right_name() {
        let mut l = Listening::new(&settings(), Ending::Provider);
        for (kind, what) in [("auth_error", Trouble::KeyRefused), ("quota_exceeded", Trouble::NoCredit), ("rate_limited", Trouble::Busy)] {
            assert!(matches!(&l.read(json(json!({ "message_type": kind, "error": "x" })))[..], [Heard::Fault(f)] if f.what == what));
        }
        assert!(l.read(json(json!({ "message_type": "session_started", "session_id": "x" }))).is_empty());
    }
}
