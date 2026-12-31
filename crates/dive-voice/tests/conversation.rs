//! Whole conversations with devices in memory and services on this computer, in real time.

mod services;

use std::time::{Duration, Instant};

use dive_voice::{Event, Provider, Settings, Trouble, Voice, check, memory::Memory, voices};
use futures_util::future::join_all;
use services::{KEY, Services, VOICE_RATE, loud};
use tokio::{sync::mpsc::{UnboundedReceiver, unbounded_channel}, time::{timeout, timeout_at}};

const ALL: [Provider; 4] = [Provider::Fish, Provider::ElevenLabs, Provider::Deepgram, Provider::OpenAi];
const SENTENCE: &str = "Open the browser and show me the weather in Berlin.";
const ANSWER: &str = "The processor is at sixty degrees and the fan is running. I closed the browser because it used four gigabytes of memory. Do you want me to delete the folder called Old?";

/// A recorded sentence at 16 kHz.
fn speech(name: &str) -> Vec<f32> {
    std::fs::read(format!("{}/tests/speech/{name}.ul", env!("CARGO_MANIFEST_DIR"))).unwrap().iter().map(|b| {
        let b = !*b as i32;
        let v = ((((b & 15) << 3) + 132) << ((b >> 4) & 7)) - 132;
        (if b & 0x80 != 0 { -v } else { v }) as f32 / 32768.0
    }).collect()
}

fn seconds(sound: &[f32]) -> Duration { Duration::from_secs_f64(sound.len() as f64 / 16000.0) }
fn ms(n: u64) -> Duration { Duration::from_millis(n) }
/// The same sound at another rate, good enough for a microphone.
fn times(sound: &[f32], factor: usize) -> Vec<f32> { sound.windows(2).flat_map(|w| (0..factor).map(move |i| w[0] + (w[1] - w[0]) * i as f32 / factor as f32)).collect() }

struct Scene {
    voice: Voice,
    devices: Memory,
    events: UnboundedReceiver<Event>,
    services: Services,
    settings: Settings,
    told: Vec<(Instant, Event)>,
}

impl Scene {
    async fn new(provider: Provider, rate: u32) -> Self {
        let (services, devices, (out, events)) = (Services::start().await, Memory::new(rate), unbounded_channel());
        let settings = Settings { provider, key: KEY.into(), voice: String::new(), language: "auto".into(), speak: true, input: String::new(), output: String::new(), base_url: Some(services.base.clone()) };
        let voice = Voice::start_with(settings.clone(), out, Box::new(devices.clone())).unwrap();
        Self { voice, devices, events, services, settings, told: Vec::new() }
    }

    /// With an open microphone that has been silent for a moment.
    async fn listening(provider: Provider) -> Self {
        let mut s = Self::new(provider, 16000).await;
        s.voice.listen(true);
        s.until("the microphone", |e| *e == Event::Listening(true)).await;
        s.wait(ms(300)).await;
        s
    }

    /// While the computer has been speaking for a while, with a real voice. The microphone hears it as well, softer, later and with a little of the room.
    async fn speaking(text: &str) -> Self {
        let mut s = Self::new(Provider::Fish, 48000).await;
        s.services.plan().voice = Some(times(&speech("computer"), 3).iter().step_by(2).map(|v| (v * 32767.0) as i16).collect());
        let (mut past, mut at) = (vec![0.0f32; 4800], 0);
        s.devices.room(Box::new(move |v| { past[at] = v + past[(at + 2400) % 4800] * 0.3; at = (at + 1) % 4800; past[(at + 2400) % 4800] * 0.2 + past[(at + 100) % 4800] * 0.05 }));
        s.voice.listen(true);
        s.until("the microphone", |e| *e == Event::Listening(true)).await;
        s.voice.say(1, text, true);
        s.wait(ms(4000)).await;
        assert_eq!(s.count(|e| matches!(e, Event::Speech(true) | Event::Heard { .. } | Event::Silent { .. })), 0, "it hears itself: {:?}", s.words());
        s
    }

    async fn until(&mut self, what: &str, fits: impl Fn(&Event) -> bool) -> Event {
        let end = Instant::now() + Duration::from_secs(12);
        loop {
            let Ok(Some(event)) = timeout_at(end.into(), self.events.recv()).await else { panic!("waited for {what} after {:?}", self.words()) };
            self.told.push((Instant::now(), event.clone()));
            if fits(&event) { return event; }
        }
    }

    async fn finished(&mut self) -> String { let Event::Finished { text, .. } = self.until("the end of the sentence", |e| matches!(e, Event::Finished { .. })).await else { unreachable!() }; text }
    async fn silent(&mut self, id: u64) { self.until("the end of the answer", |e| *e == Event::Silent { id }).await; }

    /// Lets time pass and collects what happens.
    async fn wait(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while let Ok(Some(event)) = timeout_at(end.into(), self.events.recv()).await { self.told.push((Instant::now(), event)); }
    }

    /// Everything but the levels.
    fn words(&self) -> Vec<&Event> { self.told.iter().map(|t| &t.1).filter(|e| !matches!(e, Event::Level { .. })).collect() }
    fn count(&self, fits: impl Fn(&Event) -> bool) -> usize { self.words().into_iter().filter(|e| fits(e)).count() }
    fn troubles(&self) -> Vec<Trouble> { self.words().into_iter().filter_map(|e| match e { Event::Trouble { what, .. } => Some(*what), _ => None }).collect() }
    fn spoken(&self, of: u64) -> Vec<usize> { self.words().into_iter().filter_map(|e| match e { Event::Spoken { id, characters } if *id == of => Some(*characters), _ => None }).collect() }
}

/// With a device its voice is closed, whatever it is doing.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_left_of_a_voice_that_is_dropped() {
    for busy in [false, true] {
        let mut s = Scene::listening(Provider::Fish).await;
        if busy {
            s.voice.say(1, ANSWER, true);
            s.until("the voice", |e| matches!(e, Event::Spoken { .. })).await;
            let clip = speech("open_the_browser");
            s.services.expect(SENTENCE, &clip);
            s.devices.hear(&clip);
            s.until("a word", |e| matches!(e, Event::Heard { .. })).await;
        }
        let Scene { voice, mut events, .. } = s;
        drop(voice);
        // Every part tells its news into this, so it ends with the last one of them.
        timeout(ms(2000), async { while events.recv().await.is_some() {} }).await.unwrap_or_else(|_| panic!("a part of it goes on, busy: {busy}"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_provider_hears_a_sentence_from_the_first_syllable_to_the_end() {
    join_all(ALL.map(|provider| async move {
        let mut s = Scene::listening(provider).await;
        let clip = speech("open_the_browser");
        s.services.expect(SENTENCE, &clip);
        s.devices.hear(&clip);
        assert_eq!(s.finished().await, SENTENCE, "{provider:?}");
        let texts: Vec<(usize, usize)> = s.words().into_iter().filter_map(|e| match e { Event::Heard { turn: 1, text, settled } => Some((text.chars().count(), *settled)), _ => None }).collect();
        assert!(texts.len() > 3 && texts.is_sorted() && texts.iter().all(|t| t.1 <= t.0), "{provider:?} {texts:?}");
        assert_eq!(s.count(|e| matches!(e, Event::Probably { turn: 1, text } if text == SENTENCE)), usize::from(provider != Provider::OpenAi), "{provider:?} {:?}", s.words());
        assert_eq!((s.count(|e| *e == Event::Speech(true)), s.troubles()), (1, vec![]), "{provider:?} {:?}", s.words());
        s.wait(ms(1500)).await;
        // Silence is not sent, because it costs money.
        let log = s.services.log();
        let rate = if provider == Provider::OpenAi { 24000 } else { 16000 };
        let given = log.ears[0].sound.len() as f64 / rate as f64;
        assert!(log.ears.len() == 1 && given < seconds(&clip).as_secs_f64() + 2.0, "{provider:?} {given} s");
        let arrived = loud(&log.ears[0].sound.chunks(rate / 100).flat_map(|f| f[..].iter().take(160).map(|v| *v as f32 / 32767.0)).collect::<Vec<_>>());
        assert!(arrived * 100 >= loud(&clip) * 96, "{provider:?} {arrived} of {}", loud(&clip));
    })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pause_in_the_middle_takes_the_end_back() {
    join_all(ALL[..3].iter().map(|provider| async move {
        let mut s = Scene::listening(*provider).await;
        let clip = [speech("open_the_browser"), vec![0.0; 9000], speech("yes_delete_them")].concat();
        s.services.expect("Open the browser and show me the weather in Berlin please, yes, delete them.", &clip);
        s.devices.hear(&clip);
        assert!(s.finished().await.ends_with("yes, delete them."));
        let order: Vec<char> = s.words().into_iter().filter_map(|e| match e { Event::Probably { .. } => Some('p'), Event::Resumed { turn: 1 } => Some('r'), Event::Finished { .. } => Some('f'), _ => None }).collect();
        assert_eq!(order, ['p', 'r', 'p', 'f'], "{provider:?}");
    })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_button_begins_and_ends_the_sentence() {
    join_all(ALL.map(|provider| async move {
        let mut s = Scene::new(provider, 16000).await;
        let clip = speech("yes_delete_them");
        for turn in 1..=2 {
            s.services.expect("Yes, delete them.", &clip);
            s.voice.talk(true);
            s.wait(ms(150)).await;
            s.devices.hear(&clip);
            s.wait(seconds(&clip) + ms(30)).await;
            s.voice.talk(false);
            let released = Instant::now();
            assert_eq!(s.finished().await, "Yes, delete them.", "{provider:?}");
            assert!(released.elapsed() < ms(450), "{provider:?} {:?}", released.elapsed());
            assert_eq!((s.count(|e| matches!(e, Event::Probably { .. })), s.count(|e| matches!(e, Event::Finished { .. }))), (0, turn));
            s.until("the microphone to close", |e| *e == Event::Listening(false)).await;
        }
        // Pressed by mistake.
        s.voice.talk(true);
        s.wait(ms(400)).await;
        s.voice.talk(false);
        assert_eq!(s.finished().await, "", "{provider:?}");
        assert_eq!(s.troubles(), []);
    })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn every_provider_speaks_while_the_answer_is_written() {
    let answer = ["The disk", " has 63.5 GB", " left. ", "I closed", " the browser", ", because it", " used too much", " memory."];
    let whole: String = answer.concat();
    join_all(ALL.map(|provider| { let whole = whole.clone(); async move {
        let mut s = Scene::new(provider, 48000).await;
        s.services.plan().timed = true;
        for piece in &answer[..4] { s.voice.say(7, piece, false); }
        s.until("the first word", |e| matches!(e, Event::Spoken { id: 7, .. })).await;
        for piece in &answer[4..] { s.voice.say(7, piece, false); }
        s.voice.say(7, "", true);
        s.silent(7).await;
        let spoken = s.spoken(7);
        assert!(spoken.is_sorted() && spoken.len() >= 9 && spoken.last() == Some(&whole.chars().count()), "{provider:?} {spoken:?}");
        let texts: Vec<String> = s.services.log().mouths.iter().flat_map(|m| m.texts.clone()).collect();
        assert_eq!(texts, ["The disk has 63.5 GB left.", "I closed the browser, because it used too much memory."], "{provider:?}");
        // The tone has 16 characters in a second.
        let played = s.devices.played();
        let sound = played.iter().rposition(|v| v.abs() > 0.01).unwrap() - played.iter().position(|v| v.abs() > 0.01).unwrap();
        assert!((sound as f64 / 48000.0 - (whole.len() - 1) as f64 / 16.0).abs() < 0.35, "{provider:?} {} s", sound as f64 / 48000.0);
        assert!(step(&played) < 0.012, "{provider:?} clicks, {}", step(&played));
        assert_eq!(s.troubles(), []);
    }})).await;
}

/// The largest jump from one sample to the next. A tone of 240 Hz with this loudness has 0.0094.
fn step(sound: &[f32]) -> f32 { sound.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max) }

#[tokio::test(flavor = "multi_thread")]
async fn a_hush_is_silent_in_50_ms_and_does_not_click() {
    let mut s = Scene::new(Provider::Fish, 48000).await;
    let text = "This is a long sentence that nobody wants to hear to its end, because it goes on and on and on.";
    s.voice.say(1, text, false);
    s.until("some words", |e| matches!(e, Event::Spoken { characters, .. } if *characters > 15)).await;
    let before = s.devices.played().len();
    s.voice.hush();
    s.silent(1).await;
    s.wait(ms(300)).await;
    let played = s.devices.played();
    let last = played.iter().rposition(|v| *v != 0.0).unwrap();
    let silent = (last as f64 - before as f64) / 48.0 + dive_voice::memory::DELAY.as_millis() as f64;
    println!("silent after {silent:.0} ms, largest step {}", step(&played));
    assert!(silent < 50.0 && step(&played) < 0.012, "{silent} ms, {}", step(&played));
    let spoken = *s.spoken(1).last().unwrap();
    assert!((16..60).contains(&spoken), "{spoken}");
    // What the model still writes of the old answer is not spoken, and the next one is not affected.
    s.voice.say(1, " More of the old one.", true);
    s.voice.say(2, "Done.", true);
    s.silent(2).await;
    assert_eq!((s.spoken(2), s.spoken(1).last().copied(), s.count(|e| *e == Event::Silent { id: 1 })), (vec![5], Some(spoken), 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_speaks_is_not_talked_over() {
    let mut s = Scene::speaking(ANSWER).await;
    let user = speech("yes_delete_them");
    // Where both speak at once, the canceller takes away some of the user as well.
    s.services.plan().turns.push_back(("Yes, delete them.".into(), loud(&user) * 7 / 10));
    s.devices.hear(&times(&user, 3));
    let begun = Instant::now();
    s.until("the user", |e| *e == Event::Speech(true)).await;
    println!("silent {} ms after the first syllable", begun.elapsed().as_millis());
    assert!(begun.elapsed() < ms(700));
    s.silent(1).await;
    let spoken = *s.spoken(1).last().unwrap();
    assert!((40..110).contains(&spoken), "{spoken}");
    assert_eq!(s.finished().await, "Yes, delete them.");
    assert_eq!(s.spoken(1).last(), Some(&spoken));
    let log = s.services.log();
    assert!(log.ears.iter().any(|e| e.said.iter().any(|t| t.starts_with("The processor is")) || e.first["context"]["history"][0]["text"].is_string()), "the provider was not told what was said");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_noise_interrupts_only_for_a_moment() {
    let mut s = Scene::speaking(ANSWER).await;
    // Nobody finds a word in it.
    s.devices.hear(&times(&speech("yes_delete_them"), 3));
    s.until("the noise", |e| *e == Event::Speech(true)).await;
    let (at, before) = (s.told.len(), *s.spoken(1).last().unwrap());
    s.silent(1).await;
    assert_eq!((s.spoken(1).last(), s.count(|e| matches!(e, Event::Heard { .. } | Event::Trouble { .. }))), (Some(&ANSWER.len()), 0), "{:?}", s.words());
    assert!(s.spoken(1).is_sorted(), "{:?}", s.spoken(1));
    let after = s.told[at..].iter().find(|t| matches!(t.1, Event::Spoken { characters, .. } if characters > before)).unwrap().0 - s.told[at - 1].0;
    let said = s.services.log().mouths.iter().flat_map(|m| m.texts.clone()).collect::<Vec<_>>().join(" ");
    let again = said.strip_prefix(ANSWER).unwrap().trim();
    println!("the next new word comes after {} ms", after.as_millis());
    assert!(ANSWER.ends_with(again) && (ANSWER.len() - before..ANSWER.len() - before + 45).contains(&again.len()), "{before} {said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_said_while_the_user_speaks_waits_for_his_last_word() {
    let mut s = Scene::listening(Provider::Fish).await;
    let clip = speech("open_the_browser");
    s.services.expect(SENTENCE, &clip);
    s.devices.hear(&clip);
    s.until("the first words", |e| matches!(e, Event::Heard { .. })).await;
    s.voice.say(1, "The folder is open.", true);
    assert_eq!((s.finished().await.as_str(), s.spoken(1)), (SENTENCE, vec![]));
    s.silent(1).await;
    assert_eq!(s.spoken(1).last(), Some(&19));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_connection_loses_no_word_and_is_not_worth_a_message() {
    let mut s = Scene::listening(Provider::Fish).await;
    let clip = speech("open_the_browser");
    s.services.expect(SENTENCE, &clip);
    s.services.expect(SENTENCE, &clip);
    s.services.plan().cut_ear = Some(90);
    // The plan is for the next connection, so the open one has to go first.
    s.voice.change(Settings { language: "en".into(), ..s.settings.clone() });
    s.wait(ms(300)).await;
    s.devices.hear(&clip);
    assert_eq!(s.finished().await, SENTENCE);
    assert_eq!((s.troubles(), s.count(|e| matches!(e, Event::Finished { .. }))), (vec![], 1));
    let log = s.services.log();
    assert_eq!((log.ears.len(), log.ears[1].closed, log.ears[2].first["language_hints"][0].as_str()), (3, true, Some("en")));
    assert!(log.ears[2].sound.len() as f64 / 16000.0 > seconds(&clip).as_secs_f64(), "the new connection did not get the beginning");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_breaks_goes_on_with_the_next_sentence() {
    let mut s = Scene::new(Provider::Fish, 48000).await;
    s.services.plan().cut_mouth = Some(1);
    let text = "The first sentence is short. The second one is a little longer. And here is the third.";
    s.voice.say(3, text, true);
    s.silent(3).await;
    assert_eq!((s.spoken(3).last(), s.troubles()), (Some(&text.len()), vec![]));
    assert!(s.spoken(3).is_sorted());
    let log = s.services.log();
    let texts: Vec<Vec<String>> = log.mouths.iter().map(|m| m.texts.clone()).filter(|t| !t.is_empty()).collect();
    assert_eq!(texts, [vec!["The first sentence is short."], vec!["The second one is a little longer.", "And here is the third."]]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_is_told_once_and_a_new_key_ends_it() {
    for (status, body, what) in [(401, "", Trouble::KeyRefused), (402, "", Trouble::NoCredit)] {
        let mut s = Scene::new(Provider::Fish, 16000).await;
        s.services.plan().refuse = Some((status, body));
        s.voice.listen(true);
        s.until("the trouble", |e| matches!(e, Event::Trouble { place: "voice", .. })).await;
        s.devices.hear(&speech("yes_delete_them"));
        s.voice.say(1, "Nobody hears this.", true);
        s.silent(1).await;
        s.wait(ms(2500)).await;
        assert!(s.troubles().iter().all(|t| *t == what) && s.troubles().len() <= 2, "{status} {:?}", s.troubles());
        assert_eq!(s.count(|e| *e == Event::Listening(true)), 0);
        s.services.plan().refuse = None;
        s.voice.change(Settings { key: format!("{KEY} "), ..s.settings.clone() });
        s.until("the microphone", |e| *e == Event::Listening(true)).await;
        s.voice.say(2, "Done.", true);
        s.until("the voice", |e| matches!(e, Event::Spoken { id: 2, .. })).await;
    }
    let mut s = Scene::new(Provider::Deepgram, 16000).await;
    s.voice.change(Settings { key: " ".into(), ..s.settings.clone() });
    s.voice.talk(true);
    s.until("the trouble", |e| matches!(e, Event::Trouble { place: "voice", what: Trouble::NoKey, .. })).await;
    s.voice.talk(false);
    assert_eq!(s.finished().await, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_that_the_service_repeats_is_not_told_on() {
    let mut s = Scene::new(Provider::OpenAi, 16000).await;
    s.services.plan().refuse = Some((401, r#"{"error":{"message":"Incorrect API key provided: good."}}"#));
    s.voice.listen(true);
    s.voice.say(1, "Done.", true);
    s.silent(1).await;
    s.wait(ms(500)).await;
    assert_eq!(s.troubles(), [Trouble::KeyRefused; 2]);
    assert!(s.count(|e| matches!(e, Event::Trouble { detail, .. } if detail.contains("Incorrect") && !detail.contains(KEY))) == 2, "{:?}", s.words());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_without_a_network_comes_back_by_itself() {
    let mut s = Scene::new(Provider::Fish, 16000).await;
    s.services.plan().refuse = Some((503, "busy"));
    s.voice.listen(true);
    s.until("the trouble", |e| matches!(e, Event::Trouble { place: "voice", what: Trouble::Busy, .. })).await;
    let clip = speech("open_the_browser");
    s.services.expect(SENTENCE, &clip);
    s.devices.hear(&clip);
    s.wait(seconds(&clip) + ms(500)).await;
    s.services.plan().refuse = None;
    // It was said while nobody could hear it, but not long ago.
    assert_eq!(s.finished().await, SENTENCE);
    assert_eq!(s.troubles(), [Trouble::Busy]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_connection_loses_nothing_of_what_the_button_recorded() {
    let mut s = Scene::new(Provider::Fish, 16000).await;
    s.services.plan().slow = ms(3500);
    let clip = speech("yes_delete_them");
    s.services.expect("Yes, delete them.", &clip);
    s.voice.talk(true);
    s.wait(ms(100)).await;
    s.devices.hear(&clip);
    s.wait(seconds(&clip)).await;
    s.voice.talk(false);
    assert_eq!(s.finished().await, "Yes, delete them.");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_that_comes_too_late_is_not_a_second_request() {
    let mut s = Scene::listening(Provider::Fish).await;
    s.services.plan().late = ms(5500);
    let clip = speech("open_the_browser");
    s.services.expect(SENTENCE, &clip);
    s.devices.hear(&clip);
    assert!(!s.finished().await.is_empty());
    s.wait(ms(4000)).await;
    assert_eq!(s.count(|e| matches!(e, Event::Finished { .. })), 1, "{:?}", s.words());
    // The next sentence is heard all the same.
    s.services.plan().late = ms(0);
    s.services.expect(SENTENCE, &clip);
    s.devices.hear(&clip);
    assert_eq!(s.finished().await, SENTENCE);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_opens_and_then_refuses_is_not_asked_without_a_pause() {
    for (provider, sick) in [(Provider::ElevenLabs, serde_json::json!({ "message_type": "unaccepted_terms", "error": "x" })), (Provider::Fish, serde_json::json!({ "type": "error", "code": "concurrency", "message": "too many", "recoverable": false }))] {
        let mut s = Scene::new(provider, 16000).await;
        s.services.plan().sick = Some(sick);
        s.voice.listen(true);
        s.wait(ms(4000)).await;
        assert_eq!(s.troubles().len(), 1, "{provider:?} {:?}", s.troubles());
        assert!((2..8).contains(&s.services.log().tries), "{provider:?} {}", s.services.log().tries);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_time_without_a_service_ends_when_it_is_back() {
    let mut s = Scene::new(Provider::Fish, 16000).await;
    s.services.plan().refuse = Some((503, "busy"));
    s.voice.listen(true);
    s.wait(Duration::from_secs(21)).await;
    s.services.plan().refuse = None;
    s.services.plan().slow = ms(200);
    let before = s.services.log().tries;
    s.wait(ms(500)).await;
    s.wait(Duration::from_secs(16)).await;
    assert_eq!(s.count(|e| *e == Event::Listening(true)), 1);
    assert!(s.services.log().tries - before < 4, "{} attempts", s.services.log().tries - before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_senseless_wish_when_to_try_again_does_no_harm() {
    let mut s = Scene::new(Provider::Fish, 16000).await;
    { let mut plan = s.services.plan(); (plan.refuse, plan.again) = (Some((429, "slow down")), Some("18446744073709551615")); }
    s.voice.listen(true);
    s.wait(ms(500)).await;
    s.services.plan().refuse = None;
    let clip = speech("open_the_browser");
    s.services.expect(SENTENCE, &clip);
    s.devices.hear(&clip);
    assert_eq!(s.finished().await, SENTENCE);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_of_the_service_is_not_worth_a_message() {
    let mut s = Scene::new(Provider::Fish, 16000).await;
    { let mut plan = s.services.plan(); (plan.cut_ear, plan.polite) = (Some(90), true); }
    s.voice.listen(true);
    // The connection is not new any more when it goes.
    s.wait(ms(2500)).await;
    let clip = speech("open_the_browser");
    for _ in 0..2 { s.services.expect(SENTENCE, &clip); }
    s.devices.hear(&clip);
    assert_eq!((s.finished().await.as_str(), s.troubles()), (SENTENCE, vec![]));
    assert_eq!(s.services.log().ears.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_refusal_of_an_old_key_does_not_stop_the_new_one() {
    let mut s = Scene::new(Provider::Fish, 16000).await;
    s.services.plan().slow = ms(600);
    s.voice.change(Settings { key: "wrong".into(), ..s.settings.clone() });
    s.voice.talk(true);
    s.wait(ms(200)).await;
    s.voice.change(s.settings.clone());
    let clip = speech("open_the_browser");
    s.services.expect(SENTENCE, &clip);
    s.devices.hear(&clip);
    s.wait(seconds(&clip) + ms(50)).await;
    s.voice.talk(false);
    assert_eq!((s.finished().await.as_str(), s.troubles()), (SENTENCE, vec![]));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_told_about_speech_after_the_microphone_has_closed() {
    let mut s = Scene::new(Provider::Fish, 16000).await;
    let clip = speech("open_the_browser");
    s.services.expect(SENTENCE, &clip);
    s.voice.talk(true);
    s.wait(ms(200)).await;
    s.devices.hear(&clip);
    // Released while the last word is still in the air.
    s.wait(seconds(&clip) - ms(300)).await;
    s.voice.talk(false);
    s.until("the microphone to close", |e| *e == Event::Listening(false)).await;
    s.wait(ms(600)).await;
    assert_eq!((s.words().last(), s.count(|e| *e == Event::Speech(false))), (Some(&&Event::Listening(false)), 1), "{:?}", s.words());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_answer_is_told_once_even_if_its_connection_broke() {
    let mut s = Scene::new(Provider::Fish, 48000).await;
    s.services.plan().cut_mouth = Some(1);
    s.voice.say(3, "The first sentence is not very long. The second one is a little longer. And here is the third.", true);
    s.until("some words", |e| matches!(e, Event::Spoken { characters, .. } if *characters > 12)).await;
    s.voice.hush();
    s.wait(ms(500)).await;
    assert_eq!(s.count(|e| *e == Event::Silent { id: 3 }), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_speaker_an_answer_is_given_up_once_and_costs_nothing_more() {
    let mut s = Scene::new(Provider::Fish, 48000).await;
    s.devices.refuse(Some(Trouble::NoDevice));
    for piece in ["One sentence. ", "A second sentence. ", "A third sentence. ", "The end."] { s.voice.say(1, piece, false); s.wait(ms(500)).await; }
    s.voice.say(1, "", true);
    s.wait(ms(300)).await;
    assert_eq!((s.count(|e| *e == Event::Silent { id: 1 }), s.troubles().len()), (1, 1));
    let texts: usize = s.services.log().mouths.iter().map(|m| m.texts.len()).sum();
    assert!(texts <= 1, "{texts} sentences were paid for");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_without_an_end_does_not_hold_up_the_next() {
    let mut s = Scene::new(Provider::Fish, 48000).await;
    s.voice.say(1, "Here is the first. And then", false);
    s.wait(ms(300)).await;
    s.voice.say(2, "Done.", true);
    s.silent(2).await;
    assert_eq!((s.spoken(1).last(), s.spoken(2).last(), s.count(|e| *e == Event::Silent { id: 1 })), (Some(&27), Some(&5), 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn devices_may_come_and_go() {
    let mut s = Scene::new(Provider::Fish, 16000).await;
    s.devices.refuse(Some(Trouble::NoPermission));
    s.voice.listen(true);
    s.until("the trouble", |e| matches!(e, Event::Trouble { place: "microphone", what: Trouble::NoPermission, .. })).await;
    s.voice.say(1, "Nobody hears this.", true);
    s.until("the trouble", |e| matches!(e, Event::Trouble { place: "speaker", .. })).await;
    s.silent(1).await;
    s.wait(ms(2500)).await;
    assert_eq!((s.troubles().len(), s.spoken(1).len()), (2, 0));
    s.devices.refuse(None);
    s.until("the microphone", |e| *e == Event::Listening(true)).await;
    let clip = speech("yes_delete_them");
    s.services.expect("Yes, delete them.", &clip);
    s.devices.hear(&clip);
    assert_eq!(s.finished().await, "Yes, delete them.");
    // Pulled out in the middle of an answer and plugged in again at once: it goes on where it was.
    let text = "One two three four five six seven eight nine ten eleven twelve thirteen fourteen.";
    s.voice.say(2, text, true);
    s.until("some words", |e| matches!(e, Event::Spoken { id: 2, characters } if *characters > 20)).await;
    s.devices.refuse(Some(Trouble::NoDevice));
    s.devices.refuse(None);
    s.silent(2).await;
    assert_eq!(s.spoken(2).last(), Some(&text.len()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_person_is_heard_and_a_television_is_not() {
    let mut s = Scene::listening(Provider::Fish).await;
    let (first, second) = (speech("open_the_browser"), speech("yes_delete_them"));
    s.services.expect(SENTENCE, &first);
    s.devices.hear(&first);
    assert_eq!(s.finished().await, SENTENCE);
    s.services.plan().stranger = true;
    s.services.plan().turns.push_back(("And now the news.".into(), 60));
    s.devices.hear(&second.iter().map(|v| v * 0.2).collect::<Vec<_>>());
    s.wait(ms(2600)).await;
    assert_eq!(s.count(|e| matches!(e, Event::Heard { turn: 2, .. } | Event::Probably { turn: 2, .. } | Event::Finished { turn: 2, .. })), 0, "{:?}", s.words());
    s.services.expect("Yes, delete them.", &second);
    s.devices.hear(&second);
    assert_eq!(s.finished().await, "Yes, delete them.");
    // Their next sentence is judged by a new connection.
    s.services.plan().stranger = false;
    s.services.expect("Yes, delete them.", &second);
    s.devices.hear(&second);
    s.until("the early end", |e| matches!(e, Event::Probably { turn: 3, .. })).await;
    assert_eq!(s.services.log().ears.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_silence_closes_the_connection_and_the_next_word_opens_it() {
    let mut s = Scene::listening(Provider::Fish).await;
    s.wait(Duration::from_secs(21)).await;
    assert!(s.services.log().ears[0].closed && s.services.log().ears[0].sound.is_empty());
    let clip = speech("open_the_browser");
    s.services.expect(SENTENCE, &clip);
    s.devices.hear(&clip);
    assert_eq!(s.finished().await, SENTENCE);
    assert_eq!((s.services.log().ears.len(), s.count(|e| matches!(e, Event::Listening(_))), s.troubles()), (2, 1, vec![]));
    s.voice.listen(false);
    s.until("the microphone to close", |e| *e == Event::Listening(false)).await;
    s.wait(ms(300)).await;
    assert!(s.services.log().ears[1].closed);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_level_moves_with_the_sound() {
    let mut s = Scene::listening(Provider::Fish).await;
    s.told.clear();
    let clip = speech("open_the_browser");
    s.devices.hear(&clip);
    let begun = Instant::now();
    s.wait(seconds(&clip) + ms(600)).await;
    let levels: Vec<(f32, f32)> = s.told.iter().filter_map(|(t, e)| match e { Event::Level { microphone, .. } => Some((t.duration_since(begun).as_secs_f32(), *microphone)), _ => None }).collect();
    let rate = levels.len() as f32 / levels.last().unwrap().0;
    assert!((26.0..34.0).contains(&rate), "{rate} in a second");
    assert!(levels.iter().all(|l| (0.0..=1.0).contains(&l.1)) && levels.iter().any(|l| l.1 > 0.6));
    assert!(levels.last().unwrap().1 < 0.1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_is_checked_and_the_voices_are_listed() {
    let s = Services::start().await;
    let base = Some(s.base.as_str());
    for provider in ALL {
        assert_eq!(check(provider, KEY, base).await, Ok(()), "{provider:?}");
        assert_eq!(check(provider, "wrong", base).await, Err(Trouble::KeyRefused), "{provider:?}");
        assert_eq!(check(provider, "", base).await, Err(Trouble::NoKey));
        let list = voices(provider, KEY, base).await.unwrap();
        assert!(!list.is_empty() && list.iter().all(|v| !v.id.is_empty() && !v.name.is_empty()), "{provider:?}");
        match provider {
            Provider::Fish => assert_eq!((list.len(), list[0].id.as_str(), list[0].name.as_str()), (251, "mine", "My own voice")),
            Provider::ElevenLabs => assert_eq!(list.iter().map(|v| v.languages.len()).collect::<Vec<_>>(), [1, 2]),
            _ => {}
        }
    }
    s.plan().refuse = Some((402, ""));
    assert_eq!(check(Provider::Fish, KEY, base).await, Err(Trouble::NoCredit));
    assert_eq!(check(Provider::Fish, KEY, Some("http://127.0.0.1:9")).await, Err(Trouble::Network));
}

#[test]
fn without_a_runtime_there_is_an_error_and_no_panic() {
    let settings = Settings { provider: Provider::Fish, key: KEY.into(), voice: String::new(), language: "auto".into(), speak: true, input: String::new(), output: String::new(), base_url: None };
    assert!(Voice::start_with(settings, unbounded_channel().0, Box::new(Memory::new(VOICE_RATE as u32))).is_err());
}
