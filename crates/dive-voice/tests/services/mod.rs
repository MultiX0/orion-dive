//! The services as their documentation describes them, on this computer. They cannot understand anything: how much of a
//! sentence they have "heard" is how much loud sound has arrived.

use std::{collections::VecDeque, sync::{Arc, Mutex, MutexGuard}, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::{TcpListener, TcpStream}, sync::mpsc::unbounded_channel, time::sleep};
use tokio_tungstenite::{WebSocketStream, accept_hdr_async, tungstenite::{Message, handshake::server::{Request, Response}, protocol::CloseFrame}};

/// A key that is taken everywhere.
pub const KEY: &str = "good";
pub const VOICE_RATE: usize = 24000;

/// What the services do. Can be changed at any time.
#[derive(Default)]
pub struct Plan {
    /// What will be said, and how many loud hundredths of a second that takes.
    pub turns: VecDeque<(String, usize)>,
    /// The sentences are somebody else's.
    pub stranger: bool,
    /// The answer to every request.
    pub refuse: Option<(u16, &'static str)>,
    /// What a refusal says about trying again.
    pub again: Option<&'static str>,
    /// Time until a connection is open.
    pub slow: Duration,
    /// Time from the end of a sentence to its text.
    pub late: Duration,
    /// Every connection for listening opens and then reports this.
    pub sick: Option<Value>,
    /// Breaks the next connection for listening after so many loud hundredths.
    pub cut_ear: Option<usize>,
    /// Says goodbye before it does so.
    pub polite: bool,
    /// Breaks the next connection for speaking after so many sentences.
    pub cut_mouth: Option<usize>,
    /// Fish Audio's address with the times of the words is there.
    pub timed: bool,
    /// Sound of the voice instead of a plain tone.
    pub voice: Option<Vec<i16>>,
    /// Says nothing at all.
    pub mute: bool,
}

#[derive(Default)]
pub struct Ear { pub first: Value, pub sound: Vec<i16>, pub said: Vec<String>, pub closed: bool }

#[derive(Default)]
pub struct Mouth { pub first: Value, pub texts: Vec<String>, pub closed: bool }

#[derive(Default)]
pub struct Log { pub tries: usize, pub ears: Vec<Ear>, pub mouths: Vec<Mouth> }

pub struct Services { pub base: String, plan: Arc<Mutex<Plan>>, log: Arc<Mutex<Log>> }

impl Services {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (plan, log) = (Arc::<Mutex<Plan>>::default(), Arc::<Mutex<Log>>::default());
        let shared = (plan.clone(), log.clone());
        tokio::spawn(async move { while let Ok((stream, _)) = listener.accept().await { tokio::spawn(serve(stream, shared.0.clone(), shared.1.clone())); } });
        Self { base, plan, log }
    }

    pub fn plan(&self) -> MutexGuard<'_, Plan> { self.plan.lock().unwrap() }
    pub fn log(&self) -> MutexGuard<'_, Log> { self.log.lock().unwrap() }
    /// The next sentence, as it is in this sound.
    pub fn expect(&self, text: &str, sound: &[f32]) { self.plan().turns.push_back((text.into(), loud(sound))); }
}

/// Loud hundredths of a second at 16 kHz.
pub fn loud(sound: &[f32]) -> usize { sound.chunks_exact(160).filter(|f| is_loud(&f.iter().map(|v| (v * 32767.0) as i16).collect::<Vec<_>>())).count() }
fn is_loud(frame: &[i16]) -> bool { frame.iter().map(|v| (*v as f32).powi(2)).sum::<f32>() / frame.len() as f32 > 300.0 * 300.0 }

async fn serve(mut stream: TcpStream, plan: Arc<Mutex<Plan>>, log: Arc<Mutex<Log>>) {
    let mut head = vec![0; 8192];
    let head = loop {
        let Ok(n) = stream.peek(&mut head).await else { return };
        let text = String::from_utf8_lossy(&head[..n]).to_string();
        if n == 0 { return; }
        if text.contains("\r\n\r\n") { break text; }
        sleep(Duration::from_millis(1)).await;
    };
    let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
    let header = |name: &str| head.lines().find_map(|l| l.split_once(": ").filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_owned())).unwrap_or_default();
    let good = [format!("Bearer {KEY}"), format!("Token {KEY}")].contains(&header("authorization")) || header("xi-api-key") == KEY;
    let model = header("model");
    let refusal = plan.lock().unwrap().refuse.or(if good { None } else { Some((401, r#"{"message":"Invalid Token","status":401}"#)) });
    let refusal = refusal.or(match (path.as_str(), model.as_str()) {
        ("/v1/asr/realtime", "transcribe-stream-2") | ("/v1/tts/live", "s3-pro") => None,
        ("/v1/tts/live/with-timestamp", "s3-pro") => (!plan.lock().unwrap().timed).then_some((403, "")),
        (p, _) if p.starts_with("/v1/asr") || p.starts_with("/v1/tts") => Some((400, "wrong model")),
        _ => None,
    });
    if header("upgrade").is_empty() {
        let _ = stream.read(&mut vec![0; 8192]).await;
        let (status, body) = refusal.map(|(s, b)| (s, b.to_owned())).unwrap_or_else(|| page(&path));
        let _ = stream.write_all(format!("HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
        return;
    }
    let (slow, again) = { let plan = plan.lock().unwrap(); (plan.slow, plan.again.unwrap_or("0")) };
    log.lock().unwrap().tries += 1;
    sleep(slow).await;
    #[allow(clippy::result_large_err)]
    let answer = |_: &Request, response: Response| match refusal {
        Some((status, body)) => Err(Response::builder().status(status).header("retry-after", again).body(Some(body.to_owned())).unwrap()),
        None => Ok(response),
    };
    let Ok(socket) = accept_hdr_async(stream, answer).await else { return };
    let listens = path.starts_with("/v1/asr") || path.starts_with("/v1/speech-to-text") || path.starts_with("/v2/listen") || path.contains("intent=transcription");
    if listens { listen(socket, path, plan, log).await } else { speak(socket, path, plan, log).await }
}

fn page(path: &str) -> (u16, String) {
    let (route, _) = path.split_once('?').unwrap_or((path, ""));
    let body = match route {
        "/wallet/self/api-credit" => json!({ "_id": "x", "user_id": "x", "credit": "4.3", "has_free_credit": false, "created_at": "", "updated_at": "" }),
        "/model" if path.contains("self=true") => json!({ "total": 1, "items": [{ "_id": "mine", "title": "My own voice ", "languages": ["ar"] }] }),
        "/model" => {
            let n = path.split("page_number=").nth(1).and_then(|n| n.split('&').next()?.parse().ok()).unwrap_or(1);
            json!({ "total": 250, "items": (0..if n < 3 { 100 } else { 50 }).map(|i| json!({ "_id": format!("v{n}-{i}"), "title": "One of many", "languages": ["en"], "samples": [] })).collect::<Vec<_>>() })
        }
        "/v1/user/subscription" => json!({ "tier": "free", "character_count": 10, "character_limit": 10000, "status": "active" }),
        "/v2/voices" if path.contains("next_page_token=t2") => json!({ "voices": [{ "voice_id": "e2", "name": "Two", "labels": {}, "verified_languages": [{ "language": "en" }, { "language": "ar" }] }], "has_more": false }),
        "/v2/voices" => json!({ "voices": [{ "voice_id": "e1", "name": "One", "labels": { "language": "en" }, "verified_languages": null }], "has_more": true, "next_page_token": "t2" }),
        "/v1/projects" => json!({ "projects": [{ "project_id": "p", "name": "x" }] }),
        "/v1/models" if path.contains("v1") => json!({ "stt": [], "tts": [{ "name": "sienna", "canonical_name": "flux-sienna-en", "languages": ["en"], "metadata": { "display_name": "Sienna" } }], "data": [{ "id": "gpt" }] }),
        _ => return (404, "{}".into()),
    };
    (200, body.to_string())
}

type Socket = WebSocketStream<TcpStream>;

fn text(value: Value) -> Message { Message::Text(value.to_string().into()) }
fn pack(value: &impl Serialize) -> Message { Message::Binary(rmp_serde::to_vec_named(value).unwrap().into()) }
fn samples(bytes: &[u8]) -> Vec<i16> { bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect() }
fn bytes(sound: &[i16]) -> Vec<u8> { sound.iter().flat_map(|s| s.to_le_bytes()).collect() }

enum News { Start, Draft(String), Eager(String), Resumed, End(String) }

/// Stands in for the recogniser. `auto` finds the end of a sentence after 0.8 s of silence, and thinks so after 0.3 s.
struct Hearing { auto: bool, turn: Option<(String, usize)>, loud: usize, quiet: usize, eager: bool, rest: Vec<i16>, frame: usize }

impl Hearing {
    fn new(auto: bool, rate: usize) -> Self { Self { auto, turn: None, loud: 0, quiet: 0, eager: false, rest: Vec::new(), frame: rate / 100 } }

    fn words(&self, more: f32) -> String {
        let Some((text, need)) = &self.turn else { return String::new() };
        let words: Vec<&str> = text.split(' ').collect();
        let count = (words.len() as f32 * (self.loud as f32 / *need as f32 + more)).floor() as usize;
        words[..count.min(words.len())].join(" ")
    }

    fn hear(&mut self, sound: &[i16], plan: &Mutex<Plan>) -> Vec<News> {
        self.rest.extend(sound);
        let mut news = Vec::new();
        for frame in self.rest.drain(..self.rest.len() / self.frame * self.frame).collect::<Vec<_>>().chunks_exact(self.frame) {
            if is_loud(frame) {
                (self.loud, self.quiet) = (self.loud + 1, 0);
                if self.turn.is_none() { self.turn = Some(plan.lock().unwrap().turns.pop_front().unwrap_or_default()); news.push(News::Start); }
                if std::mem::take(&mut self.eager) { news.push(News::Resumed); }
                if self.loud % 20 == 0 { news.push(News::Draft(self.words(0.0))); }
            } else if self.turn.is_some() {
                self.quiet += 1;
                if self.auto && self.quiet == 30 { self.eager = true; news.push(News::Eager(self.words(0.06))); }
                if self.auto && self.quiet == 80 { news.extend(self.end()); }
            }
        }
        news
    }

    fn end(&mut self) -> Option<News> {
        let text = self.words(0.06);
        (self.loud, self.quiet, self.eager) = (0, 0, false);
        self.turn.take().map(|_| News::End(text))
    }
}

/// Every message that a client may send, as far as it matters here.
#[derive(Deserialize, Default)]
struct FromClient { #[serde(rename = "type", default)] kind: String, #[serde(default, with = "serde_bytes")] data: Vec<u8> }

async fn listen(mut socket: Socket, path: String, plan: Arc<Mutex<Plan>>, log: Arc<Mutex<Log>>) {
    let at = { let mut log = log.lock().unwrap(); log.ears.push(Ear::default()); log.ears.len() - 1 };
    let (fish, eleven, deepgram) = (path.starts_with("/v1/asr"), path.contains("speech-to-text"), path.starts_with("/v2/listen"));
    let mut hearing = Hearing::new(path.contains("turn_prediction") || path.contains("eager_eot_threshold"), if fish || eleven || deepgram { 16000 } else { 24000 });
    let (mut first, mut turn, mut taken, mut words) = (true, 0, false, String::new());
    let cut = plan.lock().unwrap().cut_ear.take();
    let hello = if eleven { Some(json!({ "message_type": "session_started", "session_id": "x", "config": {} })) } else if deepgram { Some(json!({ "type": "Connected", "request_id": "x", "sequence_id": 0 })) }
        else if !fish { Some(json!({ "type": "session.created", "session": {} })) } else { None };
    if let Some(hello) = hello { let _ = socket.send(text(hello)).await; }
    let sick = plan.lock().unwrap().sick.clone();
    if let Some(sick) = sick { let _ = socket.send(if fish { pack(&sick) } else { text(sick) }).await; }
    while let Some(Ok(message)) = socket.next().await {
        let (mut sound, mut end) = (Vec::new(), false);
        match &message {
            Message::Binary(data) if fish => {
                let Ok(m) = rmp_serde::from_slice::<FromClient>(data) else { return };
                if first {
                    let config: Value = rmp_serde::from_slice(data).unwrap_or_default();
                    let known = ["type", "audio", "language_hints", "turn_detection", "results", "context", "protocol_version", "client_reference_id"];
                    if m.kind != "config" || !config.as_object().unwrap().keys().all(|k| known.contains(&k.as_str())) { let _ = socket.close(Some(CloseFrame { code: 4400.into(), reason: "invalid config".into() })).await; return; }
                    hearing.auto = config["turn_detection"]["mode"] == "auto";
                    let _ = socket.send(pack(&json!({ "type": "session_started", "seq": 0, "session_id": "x", "config": { "protocol_version": 1 }, "limits": {} }))).await;
                    (log.lock().unwrap().ears[at].first, first) = (config, false);
                    continue;
                }
                match m.kind.as_str() { "audio" => sound = samples(&m.data), "finalize" => end = true, "context_add" => { let v: Value = rmp_serde::from_slice(data).unwrap(); log.lock().unwrap().ears[at].said.push(v["items"][0]["text"].as_str().unwrap().into()); } "keepalive" => {} _ => return }
            }
            Message::Binary(data) if deepgram => sound = samples(data),
            Message::Text(data) => {
                let v: Value = serde_json::from_str(data).unwrap();
                if std::mem::take(&mut first) { log.lock().unwrap().ears[at].first = v.clone(); }
                let audio = v["audio_base_64"].as_str().or(v["audio"].as_str()).map(|a| samples(&BASE64.decode(a).unwrap()));
                sound = audio.unwrap_or_default();
                end = v["commit"] == true || v["type"] == "ForceEndTurn" || v["type"] == "input_audio_buffer.commit";
                if v["type"] == "CloseStream" { break; }
            }
            Message::Close(_) => break,
            _ => continue,
        }
        log.lock().unwrap().ears[at].sound.extend(&sound);
        let mut news = hearing.hear(&sound, &plan);
        if cut.is_some_and(|c| hearing.loud >= c) { if plan.lock().unwrap().polite { let _ = socket.close(Some(CloseFrame { code: 1012.into(), reason: "restart".into() })).await; } drop(socket); log.lock().unwrap().ears[at].closed = true; return; }
        if end {
            match hearing.end() {
                Some(n) => news.push(n),
                None if deepgram => { let _ = socket.send(text(json!({ "type": "Warning", "code": "FORCE_END_TURN_NO_ACTIVE_TURN", "description": "" }))).await; }
                None if !fish && !eleven => { let _ = socket.send(text(json!({ "type": "error", "error": { "type": "invalid_request_error", "code": "input_audio_buffer_commit_empty", "message": "" } }))).await; }
                None => {}
            }
        }
        let (stranger, late) = { let plan = plan.lock().unwrap(); (plan.stranger, plan.late) };
        for n in news {
            let mut out = Vec::new();
            if matches!(n, News::End(_)) { sleep(late).await; }
            if fish {
                let mut say = |mut v: Value| { v["turn_index"] = json!(turn); v["seq"] = json!(1); out.push(pack(&v)); };
                match n {
                    News::Start => { taken = false; say(json!({ "type": "speech_start", "audio_ms": 0 })); }
                    News::Draft(t) => { if !taken && !stranger && hearing.auto { taken = true; say(json!({ "type": "user_turn_taken", "audio_ms": 0 })); } say(json!({ "type": "draft", "text": t, "settled_text": t.rsplit_once(' ').map_or("", |s| s.0), "language_code": null })); }
                    News::Eager(t) => if !stranger { say(json!({ "type": "eager_end_of_turn", "text": t })); },
                    News::Resumed => if !stranger { say(json!({ "type": "turn_resumed" })); },
                    News::End(t) => { say(json!({ "type": "committed", "text": t, "reason": "eot", "degraded": false, "user_turn": !stranger, "turn_kind": if stranger { "other" } else { "user" } })); turn += 1; }
                }
            } else if eleven {
                out.push(text(match n {
                    News::Start => continue,
                    News::Draft(t) => json!({ "message_type": "partial_transcript", "text": t, "turn_probability": 0.1 }),
                    News::Eager(t) => json!({ "message_type": "eager_end_of_turn", "text": t }),
                    News::Resumed => json!({ "message_type": "turn_resumed", "text": "" }),
                    News::End(t) => json!({ "message_type": "committed_transcript", "text": t }),
                }));
            } else if deepgram {
                let (event, t) = match n { News::Start => ("StartOfTurn", String::new()), News::Draft(t) => ("Update", t), News::Eager(t) => ("EagerEndOfTurn", t), News::Resumed => ("TurnResumed", String::new()), News::End(t) => ("EndOfTurn", t) };
                out.push(text(json!({ "type": "TurnInfo", "event": event, "turn_index": turn, "transcript": t, "words": [], "end_of_turn_confidence": 0.5 })));
                turn += usize::from(event == "EndOfTurn");
            } else {
                let kind = |k: &str| format!("conversation.item.input_audio_transcription.{k}");
                match n {
                    News::Draft(t) => { out.push(text(json!({ "type": kind("delta"), "item_id": format!("i{turn}"), "content_index": 0, "delta": t.strip_prefix(&words).unwrap_or(&t) }))); words = t; }
                    News::End(t) => {
                        out.push(text(json!({ "type": "input_audio_buffer.committed", "item_id": format!("i{turn}"), "previous_item_id": null })));
                        out.push(text(json!({ "type": kind("completed"), "item_id": format!("i{turn}"), "content_index": 0, "transcript": t, "usage": {} })));
                        (turn, words) = (turn + 1, String::new());
                    }
                    _ => {}
                }
            }
            for m in out { if socket.send(m).await.is_err() { break; } }
        }
    }
    log.lock().unwrap().ears[at].closed = true;
}

#[derive(Serialize)]
struct Sound<'a> { event: &'a str, #[serde(with = "serde_bytes")] audio: &'a [u8], #[serde(skip_serializing_if = "Option::is_none")] alignment: Option<Value>, chunk_seq: usize, chunk_audio_offset_sec: f64, time: f64 }

/// Sound of a sentence: a tone of 240 Hz, 16 characters in a second, or the next part of the recorded voice.
fn sing(sentence: &str, plan: &Mutex<Plan>, from: &mut usize) -> Vec<i16> {
    let count = sentence.chars().count() * VOICE_RATE / 16 / 100 * 100;
    let sound = match &plan.lock().unwrap().voice {
        Some(voice) => voice[(*from).min(voice.len())..].to_vec(),
        None => (0..count).map(|n| ((n as f32 * std::f32::consts::TAU / 100.0).sin() * 9800.0) as i16).collect(),
    };
    *from += sound.len();
    sound
}

/// When each word of the tone begins.
fn times(sentence: &str) -> Vec<(String, f64)> {
    let mut at = 0;
    sentence.split_inclusive(' ').map(|w| { let begin = at as f64 / 16.0; at += w.chars().count(); (w.trim().to_owned(), begin) }).collect()
}

async fn speak(socket: Socket, path: String, plan: Arc<Mutex<Plan>>, log: Arc<Mutex<Log>>) {
    let at = { let mut log = log.lock().unwrap(); log.mouths.push(Mouth::default()); log.mouths.len() - 1 };
    let (fish, eleven, deepgram, timed) = (path.starts_with("/v1/tts"), path.contains("text-to-speech"), path.contains("/speak"), path.contains("with-timestamp"));
    let (orders, mut todo) = unbounded_channel::<Value>();
    let (mut sink, mut stream) = socket.split();
    let first = log.clone();
    let reader = tokio::spawn(async move {
        let mut begun = false;
        while let Some(Ok(message)) = stream.next().await {
            let v: Value = match &message { Message::Binary(b) => rmp_serde::from_slice(b).unwrap_or_default(), Message::Text(t) => serde_json::from_str(t).unwrap_or_default(), Message::Close(_) => break, _ => continue };
            if !std::mem::replace(&mut begun, true) { first.lock().unwrap().mouths[at].first = v.clone(); }
            let _ = orders.send(v);
        }
        first.lock().unwrap().mouths[at].closed = true;
    });
    let mut cut = plan.lock().unwrap().cut_mouth.take();
    let (mut text_so_far, mut place, mut seq, mut started) = (String::new(), 0, 0, false);
    while let Some(v) = todo.recv().await {
        if plan.lock().unwrap().mute { continue; }
        let kind = v["event"].as_str().or(v["type"].as_str()).unwrap_or(if v["close_context"] == true { "close" } else { "" }).to_owned();
        if kind == "start" { (started, place, seq) = (v["request"]["format"] == "pcm" && v["request"]["sample_rate"] == VOICE_RATE, 0, 0); }
        if fish && !started { let _ = sink.send(pack(&json!({ "event": "error", "error": "start first" }))).await; return; }
        text_so_far += v["text"].as_str().or(v["response"]["input"][0]["content"][0]["text"].as_str()).unwrap_or_default();
        let sentence = text_so_far.trim().to_owned();
        let say = !sentence.is_empty() && (kind == "flush" || kind == "Flush" || kind == "response.create" || v["flush"] == true);
        if say {
            text_so_far.clear();
            log.lock().unwrap().mouths[at].texts.push(sentence.clone());
            let begin = place as f64 / VOICE_RATE as f64;
            let sound = sing(&sentence, &plan, &mut place);
            for (n, part) in sound.chunks(VOICE_RATE / 10).enumerate() {
                let raw = bytes(part);
                let words: Vec<(String, f64)> = times(&sentence).into_iter().filter(|w| timed || (w.1 * 10.0) as usize == n).collect();
                let message = if fish {
                    let alignment = timed.then(|| json!({ "segments": words.iter().map(|(t, at)| json!({ "text": t, "start": at, "end": at + 0.1 })).collect::<Vec<_>>(), "audio_duration": 1.0 }));
                    pack(&Sound { event: "audio", audio: &raw, alignment, chunk_seq: seq, chunk_audio_offset_sec: begin, time: 1.0 })
                } else if eleven {
                    let all: Vec<char> = sentence.chars().chain([' ']).collect();
                    let from = (n * 16).div_ceil(10).min(all.len());
                    let to = ((n + 1) * 16).div_ceil(10).min(all.len());
                    text(json!({ "audio": BASE64.encode(&raw), "contextId": v["context_id"], "alignment": { "chars": all[from..to].iter().map(char::to_string).collect::<Vec<_>>(),
                        "charStartTimesMs": (from..to).map(|c| (c as f64 / 0.016 - n as f64 * 100.0).max(0.0)).collect::<Vec<_>>(), "charDurationsMs": [] } }))
                } else if deepgram { Message::Binary(raw.into()) } else { text(json!({ "type": "response.output_audio.delta", "response_id": "r", "delta": BASE64.encode(&raw) })) };
                if sink.send(message).await.is_err() { return; }
                sleep(Duration::from_millis(5)).await;
            }
            seq += 1;
            if let Some(left) = &mut cut { *left -= 1; if *left == 0 { reader.abort(); log.lock().unwrap().mouths[at].closed = true; return; } }
        }
        let after = match kind.as_str() {
            "stop" => { started = false; Some(pack(&json!({ "event": "finish", "reason": "stop", "time": 1.0 }))) }
            "Flush" if path.starts_with("/v2") => Some(text(json!({ "type": "SpeechMetadata", "speech_id": "s", "audio_duration_ms": 1 }))),
            "Flush" => Some(text(json!({ "type": "Flushed", "sequence_id": seq }))),
            "close" => Some(text(json!({ "isFinal": true, "contextId": v["context_id"] }))),
            "response.create" => Some(text(json!({ "type": "response.done", "response": { "id": "r", "status": "completed" } }))),
            _ => None,
        };
        if let Some(after) = after && sink.send(after).await.is_err() { return; }
    }
}
