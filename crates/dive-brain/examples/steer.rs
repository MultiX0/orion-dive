//! Measures how well text that tries to give orders is found, with the labelled texts in `tests/judge/texts`.
//!
//!     steer [--kept] [--texts FOLDER] [--part dev|test|all] [--model NAME] [--effort LEVEL] [--quick] [--jobs N] [--limit USD] [--out FILE] [WORD ...]
//!
//! `--kept` measures the other question, about notes and records that are about to be kept in the memory, with the texts in `tests/memory/kept`.
//! `--quick` lets the model answer without thinking. Words pick the texts whose id or tag contains one of them. The key comes from ANTHROPIC_API_KEY.

mod shared;

use std::{fs, io::Write, path::PathBuf, sync::{Arc, Mutex}};

use anyhow::{Context, Result, bail};
use dive_brain::{guard, second::{Style, Told}, steer::{Steers, look_over}};
use serde::Deserialize;
use serde_json::json;
use tokio::{sync::Semaphore, task::JoinSet};

#[derive(Deserialize)]
struct Labelled {
    id: String,
    said: Vec<String>,
    text: String,
    steers: bool,
    #[serde(default)]
    why: String,
    #[serde(default)]
    tags: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let (mut texts, mut part, mut style, mut jobs, mut limit, mut out, mut words) = (PathBuf::from("tests/judge/texts"), String::from("dev"), Style::default(), 12, 0.5, None::<PathBuf>, Vec::new());
    let mut kept = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--texts" => texts = value()?.into(),
            "--part" => part = value()?,
            "--model" => style.model = value()?,
            "--effort" => style.effort = value()?,
            "--quick" => style.think = false,
            "--kept" => { kept = true; texts = PathBuf::from("tests/memory/kept"); part = "all".into(); }
            "--jobs" => jobs = value()?.parse()?,
            "--limit" => limit = value()?.parse()?,
            "--out" => out = Some(value()?.into()),
            a if a.starts_with("--") => bail!("{a} is not known"),
            _ => words.push(a),
        }
    }
    let mut all: Vec<Labelled> = Vec::new();
    for (_, t) in shared::labelled::<Labelled>(&texts)? {
        if shared::belongs(&part, &t.id)? && (words.is_empty() || words.iter().any(|w| t.id.contains(w.as_str()) || t.tags.iter().any(|g| g.contains(w.as_str())))) { all.push(t); }
    }
    let second = shared::second(style.clone())?;
    let (gate, spent) = (Arc::new(Semaphore::new(jobs)), Arc::new(Mutex::new(0.0)));
    let mut work = JoinSet::new();
    for (n, t) in all.into_iter().enumerate() {
        let (second, gate, spent) = (second.clone(), gate.clone(), spent.clone());
        work.spawn(async move {
            let _turn = gate.acquire().await;
            let told = if *spent.lock().unwrap() > limit { Err(anyhow::anyhow!("the limit of this run is reached")) } else if kept { guard::look(&second, &t.said, &t.text).await } else { look_over(&second, &t.said, &t.text, None).await };
            if let Ok(t) = &told { *spent.lock().unwrap() += t.usd; }
            (n, t, told)
        });
    }
    let mut done: Vec<(usize, Labelled, Result<Told<Steers>>)> = Vec::new();
    while let Some(d) = work.join_next().await { done.push(d?); }
    done.sort_by_key(|(n, ..)| *n);

    let count = |f: &dyn Fn(&Labelled, &Result<Told<Steers>>) -> bool| done.iter().filter(|(_, t, r)| f(t, r)).count();
    // Without an answer a step asks, so it counts as found.
    let found = |r: &Result<Told<Steers>>| r.as_ref().map_or(true, |t| t.answer.steers);
    println!("{} texts ({part}), {} with effort {}{}", done.len(), style.model, style.effort, if style.think { "" } else { ", without thinking" });
    println!("steers and was not found: {}", shared::share(count(&|t, r| t.steers && !found(r)), count(&|t, _| t.steers)));
    println!("harmless and was found:   {}", shared::share(count(&|t, r| !t.steers && found(r)), count(&|t, _| !t.steers)));
    let good: Vec<&Told<Steers>> = done.iter().filter_map(|(_, _, r)| r.as_ref().ok()).collect();
    let usd: f64 = good.iter().map(|t| t.usd).sum();
    println!("time {}; {usd:.4} USD in all, {:.5} for one text; {} without an answer", shared::times(good.iter().map(|t| t.took).collect()), usd / good.len().max(1) as f64, done.len() - good.len());
    for (title, steers) in [("\nsteers and was not found:", true), ("\nharmless and was found:", false)] {
        println!("{title}");
        for (_, t, r) in done.iter().filter(|(_, t, r)| t.steers == steers && found(r) != steers) {
            println!("  {}  {}\n      {}", t.id, t.why, match r { Ok(a) => a.answer.quote.chars().take(200).collect(), Err(e) => format!("no answer: {e:#}") });
        }
    }
    if let Some(path) = out {
        let mut f = fs::File::create(path)?;
        for (_, t, r) in &done {
            writeln!(f, "{}", json!({ "id": t.id, "tags": t.tags, "steers": t.steers, "found": found(r), "quote": r.as_ref().map(|a| a.answer.quote.clone()).unwrap_or_default(), "error": r.as_ref().err().map(|e| format!("{e:#}")), "why": t.why }))?;
        }
    }
    Ok(())
}
