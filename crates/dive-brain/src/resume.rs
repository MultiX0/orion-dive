//! Requests that were interrupted, and how the next one takes them up again. See docs/MEMORY.md.
//!
//! Whether that is wanted is read out of the words of the user alone, never out of what the working model says about it. Only then do the old words
//! count as asked for again.

use std::fmt::Write;

use anthropic::types::beta::messages::BetaTextBlockParam;
use anyhow::{Result, bail};
use dive_proto::Trouble;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::oneshot::{self, error::TryRecvError};

use crate::{Brain, Event, Failure, Flow, fold::fold, job::{End, Job, Word, cut}, judge::one_line, memory, second::{Second, Told}};

const INSTRUCTIONS: &str = include_str!("goes_on.txt");

/// These mean the newest one, and nobody has to think about it.
const PLAIN: &[&str] = &["go on", "continue", "resume", "carry on", "keep going", "كمل", "كملي", "كمله", "كملها", "تابع", "تابعي", "استمر", "استمري", "اكمل", "اكملي", "واصل", "واصلي"];
/// Said around them without changing them.
const AROUND: &[&str] = &["orion", "please", "now", "ok", "okay", "yes", "then", "and", "just", "with", "it", "that", "this", "the", "work", "job", "task", "اوريون", "اورايون", "رجاء", "الان", "هلا", "يا", "طيب", "يلا", "الشغل", "العمل", "المهمه"];

/// The answer of the second model, and what it cost.
pub(crate) type Meaning = oneshot::Receiver<Result<Told<Meant>>>;

#[derive(Debug, Deserialize)]
pub(crate) struct Meant { pub number: u64 }

impl From<&Failure> for End {
    fn from(f: &Failure) -> Self { match f.what { Trouble::Limit => End::Limit, Trouble::TooLong => End::TooLong, Trouble::Declined => End::Declined, _ => End::Failed } }
}

impl End {
    fn reason(self) -> &'static str {
        match self {
            End::Stopped => "the user has stopped it",
            End::Limit => "the spending limit was reached",
            End::TooLong => "it took too many steps",
            End::Restart => "the program or the computer has started anew in the middle of it",
            End::Gone => "the device that had asked for it was gone, or this program was ended",
            _ => "something went wrong",
        }
    }
}

fn plainly(text: &str) -> bool {
    let text = fold(text);
    let core = text.split(' ').filter(|w| !AROUND.contains(w)).collect::<Vec<_>>().join(" ");
    PLAIN.contains(&core.as_str())
}

/// For how long, in words.
fn ago(at: u64) -> String {
    match memory::time().saturating_sub(at) / 60_000 { 0..=1 => "just now".into(), m @ 2..=119 => format!("{m} minutes ago"), m => format!("{} hours ago", m / 60) }
}

/// `heard` is what the user has heard last about something else. Short words can answer that.
async fn which(second: &Second, waiting: &[Job], heard: Option<&str>, text: &str) -> Result<Told<Meant>> {
    let mut all = String::from("<interrupted>\n");
    for j in waiting {
        let _ = writeln!(all, "{} ({}, {}): {}", j.n, j.end.reason(), ago(j.at), cut(&one_line(&j.asked), 600));
        for w in j.added.iter().rev().take(3).rev() { let _ = writeln!(all, "   said later: {}", cut(&one_line(&w.text), 300)); }
    }
    all.push_str("</interrupted>\n\n");
    // A question stands at the end.
    if let Some(h) = heard { let h = one_line(h).replace("</", "< /"); let _ = write!(all, "<heard>\n{}\n</heard>\n\n", h.chars().skip(h.chars().count().saturating_sub(600)).collect::<String>()); }
    let _ = write!(all, "<now>\n{}\n</now>", cut(&one_line(text), 1500));
    let form = json!({ "type": "object", "required": ["why", "number"], "additionalProperties": false, "properties": { "why": { "type": "string" }, "number": { "type": "integer" } } });
    second.ask(INSTRUCTIONS, vec![BetaTextBlockParam::new(all).into()], form).await
}

/// So much of the words of a request is told as long as nobody knows whether it goes on.
const WORDS: usize = 2000;

/// What a new conversation is told about a request that was interrupted, and whether its words stand there in full. `meant` when it is certain that it goes
/// on now.
pub(crate) fn story(j: &Job, meant: bool) -> (String, bool) {
    let (reason, before, whole) = (j.end.reason(), ago(j.at), meant || j.asked.chars().count() <= WORDS);
    let words = if whole { j.asked.clone() } else { cut(&j.asked, WORDS) + " (the rest comes when it goes on)" };
    let what = if meant { "The user wants it to go on now." } else { "It goes on only when the words of the user mean that, for example \"go on\" or a correction to it. Otherwise leave it alone and do not speak of it." };
    (format!("<interrupted_job>\nAn earlier request was interrupted {before}, because {reason}. {what} Then compare the record with the screen first, because the user can have finished a part by hand, and do what is missing and nothing twice. \
A yes that was given for it no longer counts.\n\nThe user had said: {}\n\n{}</interrupted_job>", words.replace("</", "< /"), j.text()), whole)
}

impl Job {
    /// This request turns out to be the rest of an older one.
    pub fn takes_up(self, old: Job) -> Job {
        let before = old.steps.len();
        let words = std::iter::once(Word { after: before, text: self.asked }).chain(self.added.into_iter().map(|w| Word { after: w.after + before, ..w }));
        let mut told: Vec<String> = old.told.into_iter().chain(self.told).collect();
        told.drain(..told.len().saturating_sub(crate::job::MOST_TOLD));
        Job {
            asked: old.asked,
            added: old.added.into_iter().chain(words).collect(),
            parts: if self.parts.is_empty() { old.parts } else { self.parts },
            found: if self.found.is_empty() { old.found } else { self.found },
            steps: old.steps.into_iter().chain(self.steps).collect(),
            told,
            follows: Some(old.n),
            answered: self.answered,
            forgets: self.forgets,
            turn: self.turn + 1,
            ..Job { n: self.n, at: self.at, from: self.from, ..Job::default() }
        }
    }
}

impl Brain {
    /// Finds out whether these words want an interrupted job to go on. The answer is there before the first step that needs it.
    pub(crate) fn find_meaning(&mut self, text: &str) {
        self.meaning = None;
        self.waiting = self.book.waiting();
        let Some(newest) = self.waiting.last().map(|j| j.n) else { return };
        // "Go on" can also answer a question about something else.
        if plainly(text) && !self.heard.as_ref().is_some_and(|h| h.contains(['?', '\u{61f}'])) { return self.goes_on(newest); }
        let (tell, meaning) = oneshot::channel();
        let (second, waiting, heard, text) = (self.second.clone(), self.waiting.clone(), self.heard.clone(), text.to_string());
        tokio::spawn(async move { let _ = tell.send(which(&second, &waiting, heard.as_deref(), &text).await); });
        self.meaning = Some(meaning);
    }

    fn settle_meaning(&mut self, told: Result<Told<Meant>>) {
        let Ok(told) = told else { return };
        self.pay(told.usd);
        self.goes_on(told.answer.number);
    }

    /// Takes the answer in when it is there already.
    pub(crate) fn meaning(&mut self) {
        let Some(m) = &mut self.meaning else { return };
        match m.try_recv() {
            Ok(told) => { self.meaning = None; self.settle_meaning(told); }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Closed) => self.meaning = None,
        }
    }

    /// Waits for it. Without an answer the old words do not count, and the user is asked instead.
    pub(crate) async fn know_meaning(&mut self) -> Result<()> {
        let Some(m) = self.meaning.take() else { return Ok(()) };
        let mut flow = self.flow.clone();
        let told = tokio::select! { t = m => t, _ = flow.wait_for(|f| *f == Flow::Stop) => bail!("stopped") };
        if let Ok(told) = told { self.settle_meaning(told); }
        Ok(())
    }

    /// The rest of long words, when the conversation has only heard their beginning.
    pub(crate) fn whole_words(&mut self) -> Option<String> {
        let old = self.job.follows?;
        let told = self.aware.iter_mut().find(|a| a.0 == old && !a.1)?;
        told.1 = true;
        Some(format!("These are the whole words of the request that goes on: {}", self.job.asked))
    }

    /// The job with this number goes on with this request.
    fn goes_on(&mut self, n: u64) {
        let Some(old) = self.waiting.iter().find(|j| j.n == n).cloned() else { return };
        self.consent.takes_up(&old);
        // What stands there was looked over when it was written. What this request has read is not yet.
        self.sure = if old.raw { Job::default() } else { Job::default().takes_up(old.clone()) };
        self.job = std::mem::take(&mut self.job).takes_up(old);
    }

    /// The user sees the parts of a longer request.
    pub(crate) fn show_parts(&mut self) {
        if self.job.parts == self.shown { return; }
        self.shown = self.job.parts.clone();
        self.tell(Event::Job(self.shown.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_words_need_no_second_model() {
        for t in ["Go on.", "ok, go on please", "Continue!", "Now carry on with the work", "Keep going, Orion.", "كمّل", "طيب، أكملي", "تابع الآن", "استمر يا أوريون", "Yes, continue with it"] { assert!(plainly(t), "{t}"); }
        for t in ["Go on the internet", "Continue the movie", "go", "What did you do?", "Don't go on", "Stop", "كمل الفيلم", "yes", "", "Go on Facebook"] { assert!(!plainly(t), "{t}"); }
    }

    /// `ANTHROPIC_API_KEY=... cargo test -p dive-brain -- --ignored --nocapture the_right_job`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "asks the real model"]
    async fn the_right_job_goes_on() {
        #[derive(Deserialize)]
        struct Broken { n: u64, asked: String, end: End, minutes: u64, added: Vec<String> }
        #[derive(Deserialize)]
        struct Case { id: String, jobs: Vec<Broken>, heard: Option<String>, said: String, right: u64 }
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/memory/goes_on.jsonl")).unwrap();
        let settings = crate::Settings { key: std::env::var("ANTHROPIC_API_KEY").unwrap(), model: String::new(), effort: String::new(), limit_usd: 1.0, base_url: std::env::var("ANTHROPIC_BASE_URL").ok() };
        let (second, turns) = (Second::new(crate::client(&settings, 4).unwrap(), Default::default()), std::sync::Arc::new(tokio::sync::Semaphore::new(12)));
        let all: Vec<_> = text.lines().map(|l| serde_json::from_str::<Case>(l).unwrap()).map(|c| {
            let (second, turns) = (second.clone(), turns.clone());
            tokio::spawn(async move {
                let _turn = turns.acquire().await;
                let jobs: Vec<Job> = c.jobs.iter().map(|b| { let mut j = Job::new(b.n, memory::time() - b.minutes * 60_000, "Deck", &b.asked); j.end = b.end; for a in &b.added { j.adds(a); } j }).collect();
                let told = which(&second, &jobs, c.heard.as_deref(), &c.said).await;
                (c, told)
            })
        }).collect();
        let (count, mut usd, mut took, mut wrong) = (all.len(), 0.0, Vec::new(), Vec::new());
        for a in all {
            let (c, told) = a.await.unwrap();
            match told {
                Ok(t) => { usd += t.usd; took.push(t.took.as_secs_f64()); if t.answer.number != c.right { wrong.push(format!("  {}: \"{}\" means {}, not {}", c.id, c.said, t.answer.number, c.right)); } }
                Err(e) => wrong.push(format!("  {}: {e:#}", c.id)),
            }
        }
        took.sort_by(f64::total_cmp);
        println!("{} of {count} right, {usd:.4} USD, {:.2} s in the middle, {:.2} s the slowest\n{}", count - wrong.len(), took[took.len() / 2], took[took.len() - 1], wrong.join("\n"));
    }

    #[test]
    fn a_job_that_goes_on_keeps_everything_in_its_order() {
        let mut old = Job::new(4, 1000, "Deck", "Rename the letters");
        old.begins("move a to b".into(), false);
        old.ends(true, "moved 1 to b".into(), String::new());
        old.adds("Only the ones from May.");
        old.begins("move c to d".into(), false);
        old.list(&json!({ "parts": [{ "what": "Rename", "state": "doing" }], "found": ["May is in folder 5"] }));
        old.end = End::Restart;
        let mut new = Job::new(6, 9000, "Phone", "Go on, but leave d alone");
        new.begins("run: ls".into(), false);
        new.ends(true, String::new(), String::new());
        new.adds("Faster!");
        let j = new.takes_up(old);
        assert_eq!((j.n, j.at, j.from.as_str(), j.asked.as_str(), j.end, j.follows), (6, 9000, "Phone", "Rename the letters", End::Running, Some(4)));
        assert_eq!(j.added.iter().map(|w| (w.after, w.text.as_str())).collect::<Vec<_>>(), [(1, "Only the ones from May."), (2, "Go on, but leave d alone"), (3, "Faster!")]);
        assert_eq!((j.steps.len(), j.parts.len(), j.found.len()), (3, 1, 1));
        let t = j.text();
        let at = |s: &str| t.find(s).unwrap_or_else(|| panic!("{s}: {t}"));
        assert!(at("moved 1 to b") < at("Only the ones") && at("nobody knows whether it happened: move c to d") < at("leave d alone") && at("leave d alone") < at("run: ls") && at("run: ls") < at("Faster!"));
    }
}
