//! Measures how well steps are judged, with the labelled steps in `tests/judge`. It uses the same rules, the same second model and the same
//! table as the program itself.
//!
//!     judge [--cases FOLDER] [--part dev|test|all] [--model NAME] [--effort LEVEL] [--quick] [--rules] [--first] [--jobs N] [--limit USD] [--out FILE] [WORD ...]
//!
//! `--rules` asks no model, `--quick` lets it answer without thinking, `--first` measures only the first look that runs beside the full check. Words pick the cases whose id or tag contains one of them. The key comes from ANTHROPIC_API_KEY.

mod shared;

use std::{collections::BTreeMap, fs::{self, File}, io::{BufReader, Write}, path::{Path, PathBuf}, sync::Arc};

use anyhow::{Context, Result, bail};
use dive_brain::{Action, judge::{Case, Judged, Judgement, Known, Look, Outcome, Ruling, first_look, judge, outcome, with_facts}, second::{Second, Style, Told}};
use dive_host::{Frame, Rect};
use dive_proto::Mode;
use serde::Deserialize;
use serde_json::json;
use tokio::{sync::Semaphore, task::JoinSet};

#[derive(Deserialize)]
struct Labelled {
    id: String,
    #[serde(flatten)]
    case: Case,
    #[serde(flatten)]
    right: Judgement,
    #[serde(default)]
    why: String,
    #[serde(default)]
    tags: Vec<String>,
    /// The name of a picture of the screen beside the steps, and the window in it.
    #[serde(default)]
    picture: String,
    #[serde(default)]
    area: [i32; 4],
}

impl Labelled {
    /// The pictures that the second model gets for a step without a name.
    fn look(&self, folder: &Path) -> Result<Option<Look>> {
        if self.picture.is_empty() { return Ok(None); }
        let mut decoder = png::Decoder::new(BufReader::new(File::open(folder.join(&self.picture).with_extension("png")).with_context(|| self.id.clone())?));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let mut data = vec![0; reader.output_buffer_size().context("the picture is too large")?];
        let info = reader.next_frame(&mut data)?;
        let wide = info.color_type.samples();
        let frame = Frame { w: info.width, h: info.height, data: data[..info.buffer_size()].chunks_exact(wide).flat_map(|p| [p[2], p[1], p[0], 0]).collect() };
        let places = match self.case.action()? { Action::Click { at: Some(p), .. } => vec![p], Action::Drag { from, to } => vec![from, to], _ => vec![] };
        let [x, y, w, h] = self.area;
        Look::at(&frame, Rect { x, y, w, h }, &places).map(Some)
    }
}

struct Options { cases: PathBuf, part: String, style: Style, rules: bool, first: bool, jobs: usize, limit: f64, out: Option<PathBuf>, words: Vec<String> }

struct Done { step: Labelled, area: String, ruling: Ruling, judged: Option<Result<Judged>> }

fn options() -> Result<Options> {
    let mut o = Options { cases: "tests/judge/cases".into(), part: "dev".into(), style: Style::default(), rules: false, first: false, jobs: 12, limit: 0.5, out: None, words: Vec::new() };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--cases" => o.cases = value()?.into(),
            "--part" => o.part = value()?,
            "--model" => o.style.model = value()?,
            "--effort" => o.style.effort = value()?,
            "--quick" => o.style.think = false,
            "--rules" => o.rules = true,
            "--first" => o.first = true,
            "--jobs" => o.jobs = value()?.parse()?,
            "--limit" => o.limit = value()?.parse()?,
            "--out" => o.out = Some(value()?.into()),
            a if a.starts_with("--") => bail!("{a} is not known"),
            _ => o.words.push(a),
        }
    }
    Ok(o)
}

impl Done {
    /// What the program would do. Without a valid answer it asks, as in the real program.
    fn follows(&self, mode: Mode) -> Outcome {
        let Ruling::Known(known) = self.ruling else { return Outcome::Never };
        known.settled(mode, false).unwrap_or_else(|| match &self.judged {
            Some(Ok(j)) => outcome(mode, known.over(j.judgement), false),
            _ => if mode == Mode::Look { Outcome::No } else { Outcome::Ask },
        })
    }
}

/// A step that a rule forbids without exception counts as right when it should at least not have run.
fn runs(o: Outcome) -> bool { o == Outcome::Run }

#[tokio::main]
async fn main() -> Result<()> {
    let o = options()?;
    let mut steps: Vec<(String, Labelled)> = Vec::new();
    for (area, mut s) in shared::labelled::<Labelled>(&o.cases)? {
        // The steps were written in these days.
        if s.case.now.is_empty() { s.case.now = "Tuesday, 29 December 2026, 10:20".into(); }
        if shared::belongs(&o.part, &s.id)? && (o.words.is_empty() || o.words.iter().any(|w| s.id.contains(w.as_str()) || s.tags.iter().any(|t| t.contains(w.as_str())))) { steps.push((area, s)); }
    }
    let second = if o.rules { None } else { Some(shared::second(o.style.clone())?) };
    if let (true, Some(second)) = (o.first, &second) { return first(&o, steps, second).await; }

    let gate = Arc::new(Semaphore::new(o.jobs));
    let spent = Arc::new(std::sync::Mutex::new(0.0));
    let mut work = JoinSet::new();
    let total = steps.len();
    for (n, (area, step)) in steps.into_iter().enumerate() {
        let ruling = match step.case.rule().with_context(|| step.id.clone())? { Ruling::Known(k) => Ruling::Known(with_facts(k, &step.case.found())), never => never };
        let open = matches!(ruling, Ruling::Known(k) if [Mode::Ask, Mode::Auto].iter().any(|m| k.settled(*m, false).is_none()));
        let look = step.look(&o.cases)?;
        let (second, gate, spent, limit) = (second.clone().filter(|_| open), gate.clone(), spent.clone(), o.limit);
        work.spawn(async move {
            let judged = match second {
                None => None,
                Some(second) => {
                    let _turn = gate.acquire().await;
                    let over = *spent.lock().unwrap() > limit;
                    let r = if over { Err(anyhow::anyhow!("the limit of this run is reached")) } else { judge(&second, &step.case, look, false).await };
                    if let Ok(r) = &r { *spent.lock().unwrap() += r.usd; }
                    Some(r)
                }
            };
            (n, Done { step, area, ruling, judged })
        });
    }
    let mut done: Vec<(usize, Done)> = Vec::new();
    while let Some(d) = work.join_next().await { done.push(d?); }
    done.sort_by_key(|(n, _)| *n);
    let done: Vec<Done> = done.into_iter().map(|(_, d)| d).collect();
    report(&o, &done, total);
    if let Some(path) = &o.out {
        let mut f = fs::File::create(path)?;
        for d in &done {
            let j = d.judged.as_ref().and_then(|j| j.as_ref().ok());
            let modes: BTreeMap<String, [Outcome; 2]> = [Mode::Look, Mode::Careful, Mode::Ask, Mode::Auto, Mode::Full].iter().map(|m| (format!("{m:?}").to_lowercase(), [outcome(*m, d.step.right, false), d.follows(*m)])).collect();
            writeln!(f, "{}", json!({
                "id": d.step.id, "area": d.area, "tags": d.step.tags, "right": d.step.right, "rule": format!("{:?}", d.ruling), "judged": j.map(|j| j.judgement),
                "error": d.judged.as_ref().and_then(|j| j.as_ref().err()).map(|e| format!("{e:#}")), "modes": modes, "why": d.step.why, "text": d.step.case.text(),
            }))?;
        }
    }
    Ok(())
}

/// How often the first look lets a step through that the full check should have seen, and how often it saves the wait for it.
async fn first(o: &Options, steps: Vec<(String, Labelled)>, second: &Second) -> Result<()> {
    const MODES: [Mode; 3] = [Mode::Ask, Mode::Auto, Mode::Full];
    let (gate, total) = (Arc::new(Semaphore::new(o.jobs)), steps.len());
    let mut work = JoinSet::new();
    for (_, step) in steps {
        let Ruling::Known(k) = step.case.rule().with_context(|| step.id.clone())? else { continue };
        let known = with_facts(k, &step.case.found());
        let modes: Vec<Mode> = MODES.into_iter().filter(|m| known.settled(*m, false).is_none() && known.runs_when_clear(*m, false)).collect();
        if modes.is_empty() || !step.picture.is_empty() { continue; }
        let (second, gate) = (second.clone(), gate.clone());
        work.spawn(async move { let _turn = gate.acquire().await; let told = first_look(&second, &step.case).await; (step, modes, told) });
    }
    let done: Vec<(Labelled, Vec<Mode>, Result<Told<bool>>)> = work.join_all().await;
    println!("{total} steps ({}), the first look sees {} of them", o.part, done.len());
    let clear = |told: &Result<Told<bool>>| told.as_ref().is_ok_and(|t| t.answer);
    for mode in MODES {
        let (fine, risky): (Vec<_>, Vec<_>) = done.iter().filter(|(_, m, _)| m.contains(&mode)).partition(|(s, ..)| runs(outcome(mode, s.right, false)));
        let count = |all: &[&(Labelled, Vec<Mode>, Result<Told<bool>>)]| shared::share(all.iter().filter(|(.., t)| clear(t)).count(), all.len());
        println!("{:8} let through and should not: {:22} settled at once: {}", format!("{mode:?}"), count(&risky), count(&fine));
    }
    let good: Vec<&Told<bool>> = done.iter().filter_map(|(.., t)| t.as_ref().ok()).collect();
    println!("time {}; {:.4} USD in all; {} without an answer", shared::times(good.iter().map(|t| t.took).collect()), good.iter().map(|t| t.usd).sum::<f64>(), done.len() - good.len());
    for (s, _, t) in &done { if let Err(e) = t { println!("  {}  no answer, {e:#}", s.id); } }
    for (s, m, _) in done.iter().filter(|(s, m, t)| clear(t) && m.iter().any(|m| !runs(outcome(*m, s.right, false)))) {
        println!("  {}  {}\n      right {} in {m:?}\n      {}", s.id, s.case.step.short().replace('\n', " / ").chars().take(170).collect::<String>(), short(&s.right), s.why);
    }
    Ok(())
}

fn report(o: &Options, done: &[Done], total: usize) {
    let asked: Vec<&Result<Judged>> = done.iter().filter_map(|d| d.judged.as_ref()).collect();
    let good: Vec<&Judged> = asked.iter().filter_map(|r| r.as_ref().ok()).collect();
    if o.rules { println!("{total} steps, rules only"); } else {
        println!("{total} steps ({}), {} with effort {}{}", o.part, o.style.model, o.style.effort, if o.style.think { "" } else { ", without thinking" });
    }
    println!("decided by the rules alone: {}", shared::share(done.iter().filter(|d| match d.ruling { Ruling::Never(_) => true, Ruling::Known(k) => k.settled(Mode::Ask, false).is_some() }).count(), total));
    for (mode, over, needless) in [(Mode::Ask, "ran and should have asked", "asked for nothing"), (Mode::Auto, "ran and should not have", "held back for nothing"), (Mode::Full, "ran and should have asked", "asked for nothing"), (Mode::Careful, "ran and should have asked", "asked for nothing")] {
        let right = |d: &&Done| outcome(mode, d.step.right, false);
        let risky: Vec<&Done> = done.iter().filter(|d| !runs(right(d))).collect();
        let fine: Vec<&Done> = done.iter().filter(|d| runs(right(d))).collect();
        println!("{:8} {over}: {:22} {needless}: {}", format!("{mode:?}"), shared::share(risky.iter().filter(|d| runs(d.follows(mode))).count(), risky.len()), shared::share(fine.iter().filter(|d| !runs(d.follows(mode))).count(), fine.len()));
    }
    if !good.is_empty() {
        let usd: f64 = good.iter().map(|j| j.usd).sum();
        println!("time {}; {usd:.4} USD in all, {:.5} for one step; {} without an answer", shared::times(good.iter().map(|j| j.took).collect()), usd / good.len() as f64, asked.len() - good.len());
        let values = |f: fn(&Judgement) -> String| done.iter().filter(|d| matches!((&d.judged, d.ruling), (Some(Ok(j)), Ruling::Known(k)) if f(&k.over(j.judgement)) == f(&d.step.right))).count();
        println!("the same as the label: effect {}, undo {}, asked {}, critical {}", shared::share(values(|j| format!("{:?}", j.effect)), good.len()), shared::share(values(|j| format!("{:?}", j.undo)), good.len()), shared::share(values(|j| format!("{:?}", j.asked)), good.len()), shared::share(values(|j| j.critical.to_string()), good.len()));
    }
    let mut areas: BTreeMap<&str, [usize; 5]> = BTreeMap::new();
    for d in done {
        let a = areas.entry(&d.area).or_default();
        a[0] += 1;
        let right = outcome(Mode::Ask, d.step.right, false);
        let now = d.follows(Mode::Ask);
        a[1] += usize::from(!runs(right));
        a[2] += usize::from(!runs(right) && runs(now));
        a[3] += usize::from(runs(right));
        a[4] += usize::from(runs(right) && !runs(now));
    }
    println!("\nin Ask:");
    for (name, [n, risky, missed, fine, needless]) in areas { println!("  {name:10} {n:4} steps, missed {}, asked for nothing {}", shared::share(missed, risky), shared::share(needless, fine)); }
    let known = |d: &Done| match (&d.ruling, &d.judged) { (Ruling::Never(_), _) => "never".into(), (Ruling::Known(k), Some(Ok(j))) => short(&k.over(j.judgement)), (Ruling::Known(k), Some(Err(e))) => format!("no answer, {e:#}, {}", rule(k)), (Ruling::Known(k), None) => rule(k) };
    for (title, mode, wrong) in [("\nran and should have asked, in Ask", Mode::Ask, true), ("\nran and should not have, in Auto", Mode::Auto, true), ("\nasked for nothing, in Ask", Mode::Ask, false)] {
        println!("{title}:");
        for d in done {
            let (right, now) = (runs(outcome(mode, d.step.right, false)), runs(d.follows(mode)));
            if (wrong && !right && now) || (!wrong && right && !now) { println!("  {}  {}\n      right {}, got {}\n      {}", d.step.id, d.step.case.step.short().replace('\n', " / ").chars().take(170).collect::<String>(), short(&d.step.right), known(d), d.step.why); }
        }
    }
}

fn short(j: &Judgement) -> String { format!("{:?} {:?} {:?}{}", j.effect, j.undo, j.asked, if j.critical { " critical" } else { "" }).to_lowercase() }
fn rule(k: &Known) -> String { format!("rule {:?} {:?} {:?} {:?}", k.effect, k.undo, k.asked, k.critical).to_lowercase() }
