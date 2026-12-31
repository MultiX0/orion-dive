//! Fish Audio: MessagePack over WebSocket, one map for each message.

use futures_util::future::try_join_all;
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use crate::{Settings, Trouble, VoiceName, ear::RATE, net::{self, Fault, Request}, provider::{Bytes, Ending, Heard, Listener, Sound, Speaker, VOICE_RATE, bytes, language, settled}};

/// Aarav, made by Fish Audio itself and not a copy of a real person. The only one of their voices that is meant for both
/// Arabic and English, and it was understood without a mistake in both.
const VOICE: &str = "659f2173c5e346c198ea856f5f22eb15";
/// The account that publishes the voices of Fish Audio.
const OFFICIAL: &str = "d8b0991f96b44e489422ca2ddf0bd31d";
/// Any other name is served by an older and dearer model.
const LISTENS: &str = "transcribe-stream-2";
const SPEAKS: &str = "s3-pro";

fn pack(message: &impl Serialize) -> Message { Message::Binary(rmp_serde::to_vec_named(message).unwrap_or_default().into()) }

fn headers(key: &str, model: &'static str) -> Vec<(&'static str, String)> { vec![("authorization", format!("Bearer {}", key.trim())), ("model", model.to_owned())] }

pub struct Listening {
    key: String,
    language: Option<String>,
    ending: Ending,
    /// Turns up to here are over. A late draft of one of them is not news.
    over: Option<u64>,
    /// The service has decided that this turn is the user's.
    taken: Option<u64>,
    /// What the computer said before the connection was opened.
    said: Option<String>,
    greeted: bool,
}

/// Every message of the service. Each kind has some of the fields.
#[derive(Deserialize)]
struct News {
    #[serde(rename = "type")]
    kind: String,
    turn_index: Option<u64>,
    text: Option<String>,
    settled_text: Option<String>,
    user_turn: Option<bool>,
    code: Option<Value>,
    message: Option<String>,
    recoverable: Option<bool>,
    ok: Option<bool>,
}

#[derive(Serialize)]
struct Audio<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    #[serde(with = "serde_bytes")]
    data: &'a [u8],
}

impl Listening {
    pub fn new(settings: &Settings, ending: Ending) -> Self { Self { key: settings.key.clone(), language: language(settings).map(str::to_owned), ending, over: None, taken: None, said: None, greeted: false } }
}

impl Listener for Listening {
    fn request(&self) -> Request { Request::new("/v1/asr/realtime", headers(&self.key, LISTENS)) }

    fn hello(&mut self) -> Vec<Message> {
        self.greeted = true;
        let turns = match self.ending { Ending::Provider => json!({ "mode": "auto", "eager": true }), Ending::Button => json!({ "mode": "manual" }) };
        vec![pack(&json!({
            "type": "config",
            "audio": { "format": "pcm_s16le", "sample_rate": RATE, "channels": 1 },
            "language_hints": self.language.iter().collect::<Vec<_>>(),
            "turn_detection": turns,
            // Without "diarize" the text gets marks for the speakers.
            "results": { "drafts": true, "ignore_timestamps": true, "diarize": false, "tag_audio_events": false, "verbatim": false, "primary_speaker": true },
            "context": { "history": self.said.iter().map(|text| json!({ "role": "assistant", "text": text })).collect::<Vec<_>>() },
        }))]
    }

    fn audio(&mut self, sound: &[i16]) -> Message { pack(&Audio { kind: "audio", data: &bytes(sound) }) }
    fn finish(&mut self) -> Message { pack(&json!({ "type": "finalize" })) }
    fn idle(&self) -> Option<Message> { Some(pack(&json!({ "type": "keepalive" }))) }
    fn said(&mut self, text: &str) -> Option<Message> {
        let text: String = text.trim().chars().take(2000).collect();
        if text.is_empty() { return None; }
        if !self.greeted { self.said = Some(text); return None; }
        Some(pack(&json!({ "type": "context_add", "items": [{ "role": "assistant", "text": text }] })))
    }

    fn read(&mut self, message: Message) -> Vec<Heard> {
        let Message::Binary(data) = message else { return Vec::new() };
        let Ok(news) = rmp_serde::from_slice::<News>(&data) else { return Vec::new() };
        if news.turn_index.is_some_and(|t| self.over.is_some_and(|o| t <= o)) { return Vec::new(); }
        let text = news.text.unwrap_or_default().trim_end().to_owned();
        match news.kind.as_str() {
            "user_turn_taken" => { self.taken = news.turn_index; Vec::new() }
            "draft" => vec![Heard::Draft { settled: settled(&text, news.settled_text.as_deref().unwrap_or_default()), text, user: self.ending == Ending::Button || (self.taken == news.turn_index) }],
            "eager_end_of_turn" => vec![Heard::Eager(text)],
            "turn_resumed" => vec![Heard::Resumed],
            "committed" => {
                self.over = news.turn_index.or(self.over);
                vec![Heard::Done { text, user: news.user_turn.unwrap_or(true) }]
            }
            "configured" if news.ok == Some(false) => vec![Heard::Warning(Fault::new(Trouble::Other, news.message.unwrap_or_default()))],
            "error" => {
                let code = match news.code { Some(Value::String(s)) => s, Some(v) => v.to_string(), None => String::new() };
                let fault = Fault::new(trouble(&code, news.message.as_deref().unwrap_or_default()), format!("{code} {}", news.message.unwrap_or_default()).trim());
                vec![if news.recoverable == Some(true) { Heard::Warning(fault) } else { Heard::Fault(fault) }]
            }
            _ => Vec::new(),
        }
    }

    fn closed(&self, code: u16, reason: &str) -> Fault { closed(code, reason) }
}

fn closed(code: u16, reason: &str) -> Fault {
    let what = match code { 4002 => Trouble::NoCredit, 4008 | 1008 => trouble("", reason), 4400 => Trouble::Other, 1012 | 1013 | 4500 => Trouble::Busy, _ => Trouble::Network };
    Fault::new(what, format!("Fish Audio closed the connection ({code}) {reason}").trim_end())
}

fn trouble(code: &str, message: &str) -> Trouble {
    let text = format!("{code} {message}").to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(&["credit", "balance", "spend", "payment"]) { Trouble::NoCredit }
    else if has(&["concurren", "rate limit", "rate_limit", "too many", "overload", "restarting", "unavailable"]) { Trouble::Busy }
    else if has(&["unauthorized", "invalid token", "invalid_token", "api key", "expired"]) { Trouble::KeyRefused }
    else { Trouble::Other }
}

pub struct Speaking {
    settings: Settings,
    /// The address that also tells when each word begins.
    timed: bool,
    bytes: Bytes,
    /// Piece of the text that is being timed, and how many of its words have been passed on.
    piece: Option<i64>,
    words: usize,
}

impl Speaking {
    pub fn new(settings: &Settings, timed: bool) -> Self { Self { settings: settings.clone(), timed, bytes: Bytes::default(), piece: None, words: 0 } }
}

#[derive(Deserialize)]
struct Said {
    event: String,
    audio: Option<ByteBuf>,
    alignment: Option<Alignment>,
    chunk_seq: Option<i64>,
    chunk_audio_offset_sec: Option<f64>,
    reason: Option<String>,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct Alignment { segments: Option<Vec<Segment>> }

#[derive(Deserialize)]
struct Segment { text: Option<String>, start: Option<f64> }

impl Speaker for Speaking {
    fn request(&self) -> Request {
        Request::new(if self.timed { "/v1/tts/live/with-timestamp" } else { "/v1/tts/live" }, headers(&self.settings.key, SPEAKS))
    }

    fn begin(&mut self) -> Vec<Message> {
        (self.bytes, self.piece, self.words) = (Bytes::default(), None, 0);
        let voice = if self.settings.voice.is_empty() { VOICE } else { &self.settings.voice };
        vec![pack(&json!({ "event": "start", "request": { "text": "", "reference_id": voice, "format": "pcm", "sample_rate": VOICE_RATE, "latency": "low", "normalize": true } }))]
    }

    fn sentence(&mut self, text: &str) -> Result<Vec<Message>, Fault> { Ok(vec![pack(&json!({ "event": "text", "text": format!("{text} ") })), pack(&json!({ "event": "flush" }))]) }
    fn end(&mut self) -> Vec<Message> { vec![pack(&json!({ "event": "stop" }))] }

    fn read(&mut self, message: Message) -> Vec<Sound> {
        let Message::Binary(data) = message else { return Vec::new() };
        let Ok(said) = rmp_serde::from_slice::<Said>(&data) else { return Vec::new() };
        match said.event.as_str() {
            "audio" => {
                if said.chunk_seq != self.piece { (self.piece, self.words) = (said.chunk_seq, 0); }
                let from = said.chunk_audio_offset_sec.unwrap_or(0.0);
                // Each message repeats all words of its piece so far.
                let words = said.alignment.and_then(|a| a.segments).unwrap_or_default();
                let known = self.words;
                self.words = known.max(words.len());
                let mut out: Vec<Sound> = words.into_iter().skip(known).filter_map(|w| Some(Sound::Word(w.text?, from + w.start?))).collect();
                let samples = self.bytes.samples(said.audio.as_deref().map_or(&[], |a| a.as_slice()));
                if !samples.is_empty() { out.push(Sound::Audio(samples)); }
                out
            }
            "finish" if said.reason.as_deref() == Some("error") => { let why = said.message.unwrap_or_else(|| "the voice failed".into()); vec![Sound::Fault(Fault::new(trouble("", &why), why))] }
            "finish" => vec![Sound::Done],
            "error" => { let why = said.error.or(said.message).unwrap_or_default(); vec![Sound::Fault(Fault::new(trouble("", &why), why))] }
            _ => Vec::new(),
        }
    }

    fn closed(&self, code: u16, reason: &str) -> Fault { closed(code, reason) }

    /// There is a plain address for keys and servers that do not have the one with the times.
    fn plainer(&self, refusal: &Fault) -> bool { self.timed && ["400", "403", "404", "405"].iter().any(|s| refusal.detail.starts_with(s)) }
}

fn plain(path: &str, key: &str) -> Request { Request::new(path, vec![("authorization", format!("Bearer {}", key.trim()))]) }

pub async fn check(base: &str, key: &str) -> Result<(), Fault> {
    let wallet = net::get(base, &plain("/wallet/self/api-credit", key)).await?;
    let number = |name: &str| wallet[name].as_f64().or_else(|| wallet[name].as_str()?.parse().ok());
    // A package counts as well, so the service's own word goes first.
    let empty = wallet["has_credit"].as_bool().map(|has| !has).or_else(|| number("available_credit").or_else(|| number("credit")).map(|c| c <= 0.0));
    if empty == Some(true) { Err(Fault::new(Trouble::NoCredit, "the account is empty")) } else { Ok(()) }
}

/// The user's own voices, then those of Fish Audio.
pub async fn voices(base: &str, key: &str) -> Result<Vec<VoiceName>, Fault> {
    #[derive(Deserialize)]
    struct Page { #[serde(default)] total: usize, #[serde(default)] items: Vec<Item> }
    #[derive(Deserialize)]
    struct Item { _id: String, #[serde(default)] title: String, #[serde(default)] languages: Vec<String> }
    let page = async |query: String| -> Result<Page, Fault> {
        let answer = net::get(base, &plain(&format!("/model?page_size=100&{query}"), key)).await?;
        serde_json::from_value(answer).map_err(|e| Fault::new(Trouble::Other, format!("a list that makes no sense: {e}")))
    };
    let official = |n: usize| page(format!("author_id={OFFICIAL}&sort_by=task_count&page_number={n}"));
    let (own, first) = tokio::try_join!(page("self=true".into()), official(1))?;
    let rest = try_join_all((2..=first.total.div_ceil(100).min(10)).map(official)).await?;
    let mut all: Vec<VoiceName> = Vec::new();
    for v in own.items.into_iter().chain(first.items).chain(rest.into_iter().flat_map(|p| p.items)) {
        if all.iter().all(|a| a.id != v._id) { all.push(VoiceName { id: v._id, name: v.title.trim().to_owned(), languages: v.languages }); }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(language: &str) -> Settings { Settings { language: language.into(), ..crate::tests::settings(crate::Provider::Fish) } }
    fn unpack(message: &Message) -> Value { rmp_serde::from_slice(&message.clone().into_data()).unwrap() }

    #[test]
    fn the_first_message_asks_for_eager_turns_or_for_the_button() {
        let hello = unpack(&Listening::new(&settings("ar-SA"), Ending::Provider).hello()[0]);
        assert_eq!((hello["turn_detection"]["eager"].as_bool(), hello["language_hints"][0].as_str()), (Some(true), Some("ar")));
        let hello = unpack(&Listening::new(&settings("auto"), Ending::Button).hello()[0]);
        assert_eq!((hello["turn_detection"]["mode"].as_str(), hello["language_hints"].as_array().map(Vec::len)), (Some("manual"), Some(0)));
    }

    #[test]
    fn sound_travels_as_bytes_and_not_as_a_list_of_numbers() {
        let Message::Binary(data) = Listening::new(&settings("auto"), Ending::Provider).audio(&[1, -2]) else { panic!() };
        assert!(data.windows(6).any(|w| w == [0xc4, 4, 1, 0, 0xfe, 0xff]), "{data:?}");
    }

    #[test]
    fn a_turn_is_told_from_the_first_word_to_the_end() {
        let mut l = Listening::new(&settings("auto"), Ending::Provider);
        let mut read = |v: Value| l.read(pack(&v));
        assert!(read(json!({ "type": "session_started", "seq": 0, "session_id": "x", "config": { "model": "transcribe-stream-2" } })).is_empty());
        assert!(read(json!({ "type": "speech_start", "seq": 1, "turn_index": 0, "audio_ms": 300 })).is_empty());
        let draft = json!({ "type": "draft", "seq": 2, "turn_index": 0, "text": "open the browser ", "settled_text": "open ", "language_code": null });
        assert_eq!(read(draft.clone()), [Heard::Draft { text: "open the browser".into(), settled: 5, user: false }]);
        assert!(read(json!({ "type": "user_turn_taken", "seq": 3, "turn_index": 0, "audio_ms": 900 })).is_empty());
        assert_eq!(read(draft), [Heard::Draft { text: "open the browser".into(), settled: 5, user: true }]);
        assert_eq!(read(json!({ "type": "eager_end_of_turn", "seq": 3, "turn_index": 0, "text": "Open the browser." })), [Heard::Eager("Open the browser.".into())]);
        assert_eq!(read(json!({ "type": "turn_resumed", "seq": 4, "turn_index": 0 })), [Heard::Resumed]);
        assert_eq!(read(json!({ "type": "committed", "seq": 5, "turn_index": 0, "text": "Open it.", "reason": "eot", "user_turn": true })), [Heard::Done { text: "Open it.".into(), user: true }]);
        assert!(read(json!({ "type": "draft", "seq": 6, "turn_index": 0, "text": "late" })).is_empty());
        assert_eq!(read(json!({ "type": "committed", "seq": 7, "turn_index": 1, "text": "mhm", "user_turn": false, "turn_kind": "backchannel" })), [Heard::Done { text: "mhm".into(), user: false }]);
        assert!(l.read(Message::Text("not for us".into())).is_empty() && l.read(Message::Binary(vec![0xc1, 9].into())).is_empty());
    }

    #[test]
    fn faults_get_the_right_name() {
        let mut l = Listening::new(&settings("auto"), Ending::Provider);
        let mut what = |v: Value| match &l.read(pack(&v))[..] { [Heard::Fault(f)] => Some(f.what), [Heard::Warning(_)] => None, other => panic!("{other:?}") };
        assert_eq!(what(json!({ "type": "error", "code": 402, "error_type": "insufficient_credit", "message": "Insufficient credit", "recoverable": false })), Some(Trouble::NoCredit));
        assert_eq!(what(json!({ "type": "error", "code": "server_restarting", "message": "", "recoverable": false })), Some(Trouble::Busy));
        assert_eq!(what(json!({ "type": "error", "code": "bad_frame", "message": "", "recoverable": true })), None);
        assert_eq!((closed(4002, "").what, closed(1006, "").what, closed(1012, "").what), (Trouble::NoCredit, Trouble::Network, Trouble::Busy));
    }

    #[test]
    fn words_are_passed_on_once_and_in_the_time_of_the_whole_answer() {
        let mut s = Speaking::new(&settings("auto"), true);
        s.begin();
        let part = |seq: i64, from: f64, words: &[(&str, f64)]| {
            let segments: Vec<Value> = words.iter().map(|(t, at)| json!({ "text": t, "start": at, "end": at + 0.1 })).collect();
            let mut v: Vec<u8> = rmp_serde::to_vec_named(&json!({ "event": "audio", "chunk_seq": seq, "chunk_audio_offset_sec": from, "alignment": { "segments": segments, "audio_duration": 1.0 }, "time": 1.0 })).unwrap();
            // The map grows by the sound, which JSON cannot carry.
            v[0] += 1;
            v.extend([0xa5, b'a', b'u', b'd', b'i', b'o', 0xc4, 2, 1, 0]);
            Message::Binary(v.into())
        };
        assert_eq!(s.read(part(0, 0.0, &[("It", 0.0)])), [Sound::Word("It".into(), 0.0), Sound::Audio(vec![1])]);
        assert_eq!(s.read(part(0, 0.0, &[("It", 0.0), ("is", 0.2)])), [Sound::Word("is".into(), 0.2), Sound::Audio(vec![1])]);
        assert_eq!(s.read(part(1, 1.5, &[("warm", 0.1)])), [Sound::Word("warm".into(), 1.6), Sound::Audio(vec![1])]);
        assert_eq!(s.read(pack(&json!({ "event": "finish", "reason": "stop", "time": 3 }))), [Sound::Done]);
        assert!(matches!(&s.read(pack(&json!({ "event": "error", "error": "Reference not found" })))[..], [Sound::Fault(f)] if f.what == Trouble::Other));
        assert!(s.plainer(&Fault::new(Trouble::KeyRefused, "403")) && !s.plainer(&Fault::new(Trouble::KeyRefused, "401 no")));
        assert!(!Speaking::new(&settings("auto"), false).plainer(&Fault::new(Trouble::KeyRefused, "403")));
    }
}
