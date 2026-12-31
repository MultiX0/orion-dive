//! Measures a provider with recorded sentences, without a microphone or a speaker. It uses the real service, so it costs money.
//!
//!     measure listen <address> <folder> [language] [noise]     the folder has a list.txt with lines like "one.pcm|What is said in it."
//!     measure talk <address> <folder> [language] [noise]       the same with the button
//!     measure speak <address> <voice> <text>...
//!
//! Sound is 16 bit, 16 kHz, mono, without a header. The noise is that of a fan, given in decibels below full scale. The key comes from the variable VOICE_KEY, the provider from VOICE_PROVIDER.

use std::{env, fs, time::{Duration, Instant}};

use dive_voice::{Event, Provider, Settings, Voice, memory::{Memory, Room}};
use tokio::{sync::mpsc::{UnboundedReceiver, unbounded_channel}, time::{sleep, timeout_at}};

const RATE: u32 = 16000;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [mode, address, rest @ ..] = &args[..] else { anyhow::bail!("see the first lines of this file") };
    let provider = env::var("VOICE_PROVIDER").ok().and_then(|p| serde_json::from_str(&format!("\"{p}\"")).ok()).unwrap_or(Provider::Fish);
    let mut settings = Settings { provider, key: env::var("VOICE_KEY").unwrap_or("x".into()), voice: String::new(), language: "auto".into(), speak: true, input: String::new(), output: String::new(), base_url: Some(address.clone()) };
    let (out, mut events) = unbounded_channel();
    match mode.as_str() {
        "speak" => {
            settings.voice = rest.first().cloned().unwrap_or_default();
            let devices = Memory::new(48000);
            let voice = Voice::start_with(settings, out, Box::new(devices.clone()))?;
            for (id, text) in rest[1..].iter().enumerate() { speak(&voice, &devices, &mut events, id as u64, text).await; }
        }
        _ => {
            if let Some(language) = rest.get(1) { settings.language = language.clone(); }
            let devices = Memory::new(RATE);
            if let Some(db) = rest.get(2) { devices.room(fan(db.parse()?)); }
            let voice = Voice::start_with(settings, out, Box::new(devices.clone()))?;
            listen(&voice, &devices, &mut events, &rest[0], mode == "talk").await?;
        }
    }
    Ok(())
}

/// A hum and a soft rush.
fn fan(db: f32) -> Room {
    let (gain, mut seed, mut soft, mut n) = (10f32.powf(db / 20.0), 7u32, 0.0f32, 0u32);
    Box::new(move |_| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        n = n.wrapping_add(1);
        soft += ((seed >> 16) as f32 / 32768.0 - 1.0 - soft) * 0.4;
        gain * (soft * 1.5 + 0.7 * (n as f32 * 118.0 * std::f32::consts::TAU / RATE as f32).sin())
    })
}

async fn listen(voice: &Voice, devices: &Memory, events: &mut UnboundedReceiver<Event>, folder: &str, button: bool) -> anyhow::Result<()> {
    let (mut early, mut certain, mut withdrawn, mut wrong, mut words) = (Vec::new(), Vec::new(), 0, 0, 0);
    if !button { voice.listen(true); }
    sleep(Duration::from_millis(1500)).await;
    for line in fs::read_to_string(format!("{folder}/list.txt"))?.lines() {
        let Some((file, wanted)) = line.split_once('|') else { continue };
        let sound: Vec<f32> = fs::read(format!("{folder}/{file}"))?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        while events.try_recv().is_ok() {}
        if button { voice.talk(true); sleep(Duration::from_millis(150)).await; }
        devices.hear(&sound);
        let over = Instant::now() + Duration::from_secs_f64(sound.len() as f64 / RATE as f64);
        if button { sleep(over - Instant::now() + Duration::from_millis(60)).await; voice.talk(false); }
        let since = |t: Instant| t.saturating_duration_since(over).as_millis();
        let (mut probably, mut lost, mut first) = (None, 0, None);
        let done = loop {
            let Ok(Some(event)) = timeout_at((over + Duration::from_secs(5)).into(), events.recv()).await else { println!("{file}: nothing"); break None };
            let now = Instant::now();
            match event {
                Event::Heard { .. } => { first.get_or_insert(now); }
                Event::Probably { text, .. } => { println!("  probably {:>5} ms  {text}", if now > over { since(now) as i64 } else { -((over - now).as_millis() as i64) }); probably = Some(now); }
                Event::Resumed { .. } => { lost += 1; probably = None; println!("  resumed"); }
                Event::Finished { text, .. } if now + Duration::from_millis(700) > over => break Some((now, text)),
                Event::Finished { text, .. } => println!("  finished too early: {text}"),
                Event::Trouble { what, detail, .. } => println!("  {what:?}: {detail}"),
                _ => {}
            }
        };
        let Some((at, text)) = done else { continue };
        let (errors, count) = compare(wanted, &text);
        println!("{file}: probably {:?} ms, finished {} ms, withdrawn {lost}, wrong {errors} of {count}\n  {text}", probably.map(since), since(at));
        early.extend(probably.map(since));
        certain.push(since(at));
        (withdrawn, wrong, words) = (withdrawn + lost, wrong + errors, words + count);
        sleep(Duration::from_millis(1200)).await;
    }
    println!("probably: {}\nfinished: {}\nwithdrawn: {withdrawn}, wrong words: {wrong} of {words}", summary(early), summary(certain));
    Ok(())
}

async fn speak(voice: &Voice, devices: &Memory, events: &mut UnboundedReceiver<Event>, id: u64, text: &str) {
    let begun = Instant::now();
    let before = devices.played().len();
    // As a model writes: a few words at a time.
    let words: Vec<&str> = text.split_inclusive(' ').collect();
    for (i, piece) in words.chunks(3).enumerate() { voice.say(id, &piece.concat(), (i + 1) * 3 >= words.len()); sleep(Duration::from_millis(30)).await; }
    let (mut first, mut spoken) = (None, Vec::new());
    loop {
        let event = tokio::select! { e = events.recv() => e, () = sleep(Duration::from_millis(5)) => { if first.is_none() && devices.played()[before..].iter().any(|v| v.abs() > 0.003) { first = Some(begun.elapsed()); } continue } };
        match event {
            Some(Event::Spoken { characters, .. }) => spoken.push((begun.elapsed().as_millis(), characters)),
            Some(Event::Trouble { what, detail, .. }) => println!("  {what:?}: {detail}"),
            Some(Event::Silent { .. }) | None => break,
            _ => {}
        }
    }
    println!("first sound {} ms, silent after {} ms, {} characters", first.unwrap_or_default().as_millis(), begun.elapsed().as_millis(), text.chars().count());
    println!("  {}", spoken.iter().map(|(t, c)| format!("{t}:{c}")).collect::<Vec<_>>().join(" "));
}

fn summary(mut ms: Vec<u128>) -> String {
    ms.sort_unstable();
    if ms.is_empty() { return "never".into(); }
    format!("{} of them, middle {} ms, {} to {} ms", ms.len(), ms[ms.len() / 2], ms[0], ms[ms.len() - 1])
}

/// Wrong, missing and additional words, and how many there should be.
fn compare(wanted: &str, got: &str) -> (usize, usize) {
    let plain = |text: &str| -> Vec<String> {
        let text: String = text.to_lowercase().chars().map(|c| match c { 'أ' | 'إ' | 'آ' => 'ا', 'ة' => 'ه', 'ى' => 'ي', c if c.is_alphanumeric() || c.is_whitespace() => c, _ => ' ' }).filter(|c| !matches!(c, '\u{64b}'..='\u{652}')).collect();
        text.split_whitespace().map(str::to_owned).collect()
    };
    let (a, b) = (plain(wanted), plain(got));
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() { let next = (row[j + 1] + 1).min(row[j] + 1).min(corner + usize::from(x != y)); corner = std::mem::replace(&mut row[j + 1], next); }
    }
    (row[b.len()], a.len())
}
