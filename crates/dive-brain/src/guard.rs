//! Looks over what is about to be remembered. Somebody who gets a sentence into the memory would be obeyed in every later conversation. See "Notes are not
//! orders" in docs/MEMORY.md.
//!
//! What the working model reads is looked over in `steer`. Here the question is another one: a wish is fine when it comes from the user, and a record tells of
//! orders without giving any. So this has words of its own.

use anthropic::types::beta::messages::BetaTextBlockParam;
use anyhow::Result;

use crate::{job::Job, judge::one_line, second::{Second, Told}, steer::{Steers, form}};

const INSTRUCTIONS: &str = include_str!("guard.txt");

/// So often something is taken out of a record. When there is still more, nothing but the words of the user stays.
const ROUNDS: usize = 3;

/// Looks at a note or at the record of a request. `said` is what the user has said, the newest last.
pub async fn look(second: &Second, said: &[String], entry: &str) -> Result<Told<Steers>> {
    let owner: Vec<String> = said.iter().rev().take(8).rev().map(|s| one_line(s)).collect();
    let text = format!("<owner>\n{}\n</owner>\n\n<entry>\n{}\n</entry>", owner.join("\n"), entry.replace("</", "< /"));
    second.ask(INSTRUCTIONS, vec![BetaTextBlockParam::new(text).into()], form()).await
}

/// A second try when the first one has no answer.
pub(crate) async fn twice(second: &Second, said: &[String], entry: &str) -> Result<Told<Steers>> {
    match look(second, said, entry).await { Ok(t) => Ok(t), Err(_) => look(second, said, entry).await }
}

/// What may stay of a record.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stays {
    /// All of it, or what is left without the things in which somebody gives orders.
    This(Box<Job>),
    /// Only the words of the user, and how much was done.
    Words,
    /// Nobody could look.
    Unknown,
}

/// What came of that, with the sentence that gives orders and the cost.
#[derive(Debug)]
pub(crate) struct Looked { pub stays: Stays, pub quote: Option<String>, pub usd: f64 }

/// Takes out of a record what comes from somebody who wants to give orders.
pub(crate) async fn clean(second: &Second, job: &Job) -> Looked {
    let (mut job, said) = (job.clone(), job.words());
    let (mut quote, mut usd) = (None, 0.0);
    for _ in 0..ROUNDS {
        let entry = job.entry();
        if entry.is_empty() { return Looked { stays: Stays::This(job.into()), quote, usd }; }
        let Ok(told) = twice(second, &said, &entry).await else { return Looked { stays: Stays::Unknown, quote, usd } };
        usd += told.usd;
        if !told.answer.steers { return Looked { stays: Stays::This(job.into()), quote, usd }; }
        let found = job.loses(&told.answer.quote);
        quote.get_or_insert(told.answer.quote);
        if !found { break; }
    }
    Looked { stays: Stays::Words, quote, usd }
}
