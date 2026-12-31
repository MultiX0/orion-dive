//! What was asked on this computer, one line for each request, and how it is found again. See docs/MEMORY.md.

use std::{collections::HashMap, fmt::Write, fs::File, io::{self, Read, Seek, SeekFrom}, path::Path};

use dive_proto::Stand;
use jiff::{Timestamp, ZonedDateTime, civil::Date, tz::TimeZone};
use serde::{Deserialize, Serialize};

use crate::{fold::fold, job::{End, Job, Step, cut, summed}, judge::one_line, spoken::Veil};

/// A line stays for so long, and the file may get so large. When it is larger, so much of it stays.
const LIFE: u64 = 90 * 24 * 3_600_000;
pub const LARGEST: u64 = 4_000_000;
const STAYS: usize = 3_000_000;
/// So much of a long text is written.
const TEXT: usize = 2000;
/// So many steps are written one by one, with so many letters each. The ones before them come in one line for each kind.
const STEPS: usize = 40;
const STEP: usize = 400;
/// A new conversation begins with so many lines, as far as so many tokens go, and with the steps of those from the last two hours.
const NEWEST: usize = 12;
const ROOM: usize = 1500;
const FRESH: u64 = 2 * 3_600_000;
/// So much a search brings back.
const FOUND: usize = 20;
const FOUND_ROOM: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub n: u64,
    /// When it was asked, in milliseconds since 1970.
    pub at: u64,
    /// The device that has asked.
    pub from: String,
    pub asked: String,
    /// What the user has said while it was carried out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    /// What was done, in the order in which it was done.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub did: Vec<String>,
    /// The parts that were still open at the end.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<String>,
    pub said: String,
    pub end: End,
    /// Something that was read for it has tried to give orders, or nobody has made sure that it has not. So nothing of it stands here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub left_out: bool,
}

/// About so many tokens. English has four letters in one, Arabic about two.
pub fn tokens(text: &str) -> usize { let ascii = text.bytes().filter(u8::is_ascii).count(); ascii / 4 + (text.chars().count() - ascii).div_ceil(2) }

fn local(at: u64) -> Option<ZonedDateTime> { Some(Timestamp::from_millisecond(at.try_into().ok()?).ok()?.to_zoned_datetime(TimeZone::system())) }

/// The day and the time as somebody would say it.
pub fn when(at: u64, now: u64) -> String {
    let (Some(t), Some(now)) = (local(at), local(now)) else { return "at an unknown time".into() };
    let clock = t.strftime("%H:%M");
    match (now.date(), t.date()) {
        (a, b) if a == b => format!("today {clock}"),
        (a, b) if a.yesterday().is_ok_and(|y| y == b) => format!("yesterday {clock}"),
        (a, b) if a.year() == b.year() => format!("{} {clock}", t.strftime("%A %-d %B")),
        _ => format!("{} {clock}", t.strftime("%-d %B %Y")),
    }
}

/// Only what leaves something behind. A command that merely looks something up would hide the rest.
fn tells(s: &Step) -> bool { !s.look && s.ok != Some(false) && !s.did.starts_with("read ") }

fn sentence(s: &Step) -> String {
    // "open a -> opened a" says it twice.
    let back = Some(one_line(&s.back)).filter(|b| !b.is_empty() && !s.did.starts_with("open ")).map(|b| format!(" -> {b}")).unwrap_or_default();
    format!("{}{}{back}", if s.ok.is_none() { "perhaps: " } else { "" }, cut(&one_line(&s.did), STEP))
}

impl Line {
    pub fn of(j: &Job) -> Self {
        let steps: Vec<Step> = j.steps.iter().filter(|s| tells(s)).cloned().collect();
        let (old, new) = steps.split_at(steps.len().saturating_sub(STEPS));
        let did = summed(old).lines().map(|l| l.trim_start_matches("- ").to_string()).chain(new.iter().map(sentence)).collect();
        let left = if j.end == End::Done { Vec::new() } else { j.parts.iter().filter(|p| p.state != Stand::Done).map(|p| p.what.clone()).collect() };
        let said = if j.answer.is_empty() { j.told.last().cloned().unwrap_or_default() } else { j.answer.clone() };
        Self { did, left, said: cut(&said, TEXT), left_out: false, ..Self::bare(j) }
    }

    /// The words and the end, and nothing that came from the computer.
    pub fn bare(j: &Job) -> Self { Self { n: 0, at: j.at, from: j.from.clone(), asked: cut(&j.asked, TEXT), added: j.added.iter().map(|w| cut(&w.text, TEXT)).collect(), end: j.end, left_out: true, ..Self::default() } }

    /// The steps of a request in which something was to be forgotten. `None` when it has done nothing else.
    pub fn hushed(j: &Job) -> Option<Self> { Some(Self { said: String::new(), left: Vec::new(), ..Self::of(&j.clone().hushed()) }).filter(|l| !l.did.is_empty()) }

    /// Without anything that is a secret.
    pub fn veiled(&self, veil: &mut Veil) -> Self {
        veil.whole(|v| Self { from: v.over(&self.from), asked: v.over(&self.asked), said: v.over(&self.said), added: v.all(&self.added), did: v.all(&self.did), left: v.all(&self.left), ..self.clone() })
    }

    pub fn is_old(&self, now: u64) -> bool { now.saturating_sub(self.at) > LIFE }

    fn how(&self) -> &'static str {
        match self.end { End::Done | End::Running => "", End::Stopped => " It was stopped.", End::Limit => " It ended at the spending limit.", End::Declined => " You did not want to do it.", _ => " It broke off." }
    }

    /// For the model, in words that show what comes from the user and what does not.
    fn text(&self, now: u64, steps: bool) -> String {
        // One that is on its way has no number yet.
        let number = if self.n > 0 { format!("#{} ", self.n) } else { String::new() };
        let mut t = format!("{number}{}{}. The user said: \"{}\"", when(self.at, now), if self.from.is_empty() { String::new() } else { format!(", from {}", one_line(&self.from)) }, one_line(&self.asked).replace('"', "'"));
        for a in &self.added { let _ = write!(t, " Then: \"{}\"", one_line(a).replace('"', "'")); }
        if steps && !self.did.is_empty() { let _ = write!(t, "\n  Done: {}", self.did.iter().map(|d| one_line(d)).collect::<Vec<_>>().join("; ")); }
        if !self.said.is_empty() { let _ = write!(t, "\n  You said: \"{}\"", one_line(&self.said).replace('"', "'")); }
        if self.left_out { t.push_str("\n  What came of it is left out, because it could hold orders of somebody else."); }
        t.push_str(self.how());
        if !self.left.is_empty() { let _ = write!(t, " Still open: {}.", self.left.iter().map(|l| one_line(l)).collect::<Vec<_>>().join("; ")); }
        t
    }

    /// Everything in which words are looked for.
    fn all(&self) -> String { [&self.asked, &self.said, &self.from].into_iter().chain(&self.added).chain(&self.did).chain(&self.left).cloned().collect::<Vec<_>>().join(" ") }
}

/// The lines of the file, or only the newest ones as far as so many bytes go. Half a line and one that cannot be read are left out.
pub fn read(path: &Path, bytes: Option<u64>) -> Vec<Line> {
    let text = (|| -> io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        let start = bytes.map_or(0, |b| file.metadata().map_or(0, |m| m.len().saturating_sub(b)));
        // One before it, so that a line that begins just there is not taken for a rest.
        file.seek(SeekFrom::Start(start.saturating_sub(1)))?;
        let mut text = Vec::new();
        file.read_to_end(&mut text)?;
        if start > 0 { text.drain(..text.iter().position(|b| *b == b'\n').map_or(text.len(), |i| i + 1)); }
        Ok(text)
    })();
    text.unwrap_or_default().split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice::<Line>(l).ok()).filter(|l| !l.asked.is_empty()).collect()
}

/// The lines as they stand in the file.
pub fn written(lines: &[Line]) -> Vec<u8> { lines.iter().filter_map(|l| serde_json::to_string(l).ok()).map(|l| l + "\n").collect::<String>().into_bytes() }

/// The first line, which is about the oldest.
pub fn first(path: &Path) -> Option<Line> {
    let mut line = String::new();
    io::BufRead::read_line(&mut io::BufReader::new(File::open(path).ok()?), &mut line).ok()?;
    serde_json::from_str(&line).ok()
}

/// The lines that stay when the file is too large or some of them are too old. `None` when all of them do.
pub fn thinned(lines: &[Line], size: u64, now: u64) -> Option<Vec<Line>> {
    if size <= LARGEST && !lines.iter().any(|l| l.is_old(now)) { return None; }
    let mut left = if size > LARGEST { STAYS } else { usize::MAX };
    let mut stay: Vec<Line> = lines.iter().rev().filter(|l| !l.is_old(now)).take_while(|l| { let n = serde_json::to_vec(l).map_or(0, |t| t.len() + 1); let fits = n <= left; left = left.saturating_sub(n); fits }).cloned().collect();
    stay.reverse();
    Some(stay)
}

/// What a new conversation begins with, the oldest first.
pub fn newest(lines: &[Line], now: u64) -> String {
    let mut left = ROOM;
    let mut all: Vec<String> = Vec::new();
    // The words of something that the model did not want to do could make it refuse everything that comes after.
    for l in lines.iter().rev().filter(|l| l.end != End::Declined).take(NEWEST) {
        let fresh = now.saturating_sub(l.at) < FRESH;
        // A very long one is cut, and with little room left the steps go first.
        let brief = Line { asked: cut(&l.asked, 400), said: cut(&l.said, 400), added: l.added.iter().map(|a| cut(a, 200)).collect(), ..l.clone() };
        let Some(t) = [fresh, false].into_iter().map(|steps| { let t = brief.text(now, steps); if steps { cut(&t, 2400) } else { t } }).find(|t| tokens(t) <= left) else { break };
        left -= tokens(&t);
        all.push(format!("- {t}\n"));
    }
    all.into_iter().rev().collect()
}

/// A word without what is only grammar.
fn stem(word: &str) -> &str {
    let long = |rest: &str| rest.chars().count() >= 3;
    for article in ["وال", "بال", "كال", "فال", "ال", "لل"] { if let Some(rest) = word.strip_prefix(article).filter(|r| long(r)) { return rest; } }
    word.strip_suffix('s').filter(|r| long(r) && word.is_ascii()).unwrap_or(word)
}

fn meets(asked: &str, there: &str) -> bool {
    let (a, b) = (stem(asked), stem(there));
    a == b || a.chars().count() >= 3 && b.starts_with(a) || b.chars().count() >= 4 && a.starts_with(b)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search { pub words: String, pub from: Option<Date>, pub to: Option<Date> }

/// Finds requests by words, by days or both. The best and newest ones come, in the order in which they were asked.
pub fn recall(lines: &[Line], search: &Search, now: u64) -> String {
    let words: Vec<String> = { let mut w: Vec<String> = fold(&search.words).split(' ').filter(|w| !w.is_empty()).map(Into::into).collect(); w.sort(); w.dedup(); w };
    let on = |l: &Line| { let day = local(l.at).map(|t| t.date()); search.from.is_none_or(|f| day.is_some_and(|d| d >= f)) && search.to.is_none_or(|t| day.is_some_and(|d| d <= t)) };
    let there: Vec<(&Line, Vec<bool>)> = lines.iter().filter(|l| on(l)).map(|l| { let all = fold(&l.all()); (l, words.iter().map(|w| all.split(' ').any(|t| meets(w, t))).collect()) }).collect();
    // A word that stands in every line says nothing.
    let worth: Vec<f64> = (0..words.len()).map(|i| { let n = there.iter().filter(|(_, m)| m[i]).count(); if n == 0 { 0.0 } else { 0.1 + (there.len() as f64 / n as f64).ln() } }).collect();
    let mut found: Vec<(f64, &Line)> = there.iter().map(|(l, m)| (m.iter().zip(&worth).filter(|(m, _)| **m).map(|(_, w)| w).sum(), *l)).collect();
    if !words.is_empty() {
        let best = found.iter().map(|f| f.0).fold(0.0, f64::max);
        found.retain(|f| f.0 > 0.0 && f.0 >= best * 0.5);
    }
    // The order of the file is the order of time, also when the clock was wrong.
    let place: HashMap<*const Line, usize> = lines.iter().enumerate().map(|(i, l)| (l as *const Line, i)).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(place[&(b.1 as *const Line)].cmp(&place[&(a.1 as *const Line)])));
    let count = found.len();
    let (mut left, mut shown) = (FOUND_ROOM, Vec::new());
    for (_, l) in found.into_iter().take(FOUND) {
        let t = cut(&l.text(now, true), 3000);
        // The first one always comes, however long it is.
        if tokens(&t) > left && !shown.is_empty() { break; }
        left = left.saturating_sub(tokens(&t));
        shown.push((place[&(l as *const Line)], t));
    }
    shown.sort_by_key(|s| s.0);
    if shown.is_empty() {
        let since = lines.first().map(|l| format!(" The record begins {}.", when(l.at, now))).unwrap_or_default();
        return format!("Nothing was found.{since}");
    }
    let mut t = String::new();
    if count > shown.len() { let _ = writeln!(t, "{} of {count}, look for other words or fewer days to see the rest:", shown.len()); }
    for (_, s) in shown { let _ = writeln!(t, "- {s}"); }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_798_550_711_000;
    const HOUR: u64 = 3_600_000;

    fn line(at: u64, asked: &str, did: &[&str], said: &str) -> Line { Line { n: 1, at, from: "Deck".into(), asked: asked.into(), did: did.iter().map(|d| d.to_string()).collect(), said: said.into(), end: End::Done, ..Line::default() } }

    fn several() -> Vec<Line> {
        vec![
            line(NOW - 60 * 24 * HOUR, "Where are my invoices?", &["open /office/invoices"], "They are in the office folder."),
            line(NOW - 26 * HOUR, "اكتب ملاحظة قصيرة لأخي", &["write \"راجع الساعة ٨\" into \"Text\"", "open /home/sam/ملاحظة إلى أخي.txt"], "كتبت الملاحظة."),
            line(NOW - 25 * HOUR, "Write a note for my sister", &["open /home/sam/Note for my sister.txt"], "The note is written."),
            line(NOW - 3 * HOUR, "Make it louder", &["set the volume to 50 percent -> 50 percent, before that 30 percent"], "It is louder now."),
            line(NOW - HOUR, "Print the plan", &["run: lp /home/sam/plan.pdf"], "It is printing."),
        ]
    }

    #[test]
    fn a_line_names_what_was_done_and_leaves_out_what_was_only_looked_up() {
        let mut j = Job::new(1, NOW, "Deck", "Tidy up");
        for (did, ok, look, back) in [("read storage", Some(true), false, ""), ("run: ls /home", Some(true), true, ""), ("move /a/1.txt to /b", Some(true), false, "moved 1 to /b"), ("open nowhere", Some(false), false, "there is no such program"), ("open /b", Some(true), false, "opened /b"), ("press \"Save\"", None, false, "")] {
            j.steps.push(Step { did: did.into(), ok, look, back: back.into(), ..Step::default() });
        }
        j.adds("But leave the pictures.");
        (j.answer, j.end) = ("It is tidy.".into(), End::Done);
        let l = Line::of(&j);
        assert_eq!(l.did, ["move /a/1.txt to /b -> moved 1 to /b", "open /b", "perhaps: press \"Save\""]);
        assert_eq!((l.asked.as_str(), l.added.as_slice(), l.said.as_str(), l.end), ("Tidy up", ["But leave the pictures.".to_string()].as_slice(), "It is tidy.", End::Done));
        let bare = Line::bare(&j);
        assert!(bare.did.is_empty() && bare.said.is_empty() && bare.asked == "Tidy up" && bare.added.len() == 1);
        // A long one stays a line that somebody can read.
        for i in 0..400 { j.steps.push(Step { did: format!("move /letters/{i:03}.txt to /done"), ok: Some(true), ..Step::default() }); }
        let l = Line::of(&j);
        assert!(l.did.len() < 50 && serde_json::to_string(&l).unwrap().len() < 9000 && l.did.last().unwrap().contains("399") && l.did[0].starts_with("move, "), "{:?}", l.did);
    }

    #[test]
    fn a_new_conversation_begins_with_the_newest_and_with_the_steps_of_the_last_two_hours() {
        let t = newest(&several(), NOW);
        let at = |s: &str| t.find(s).unwrap_or_else(|| panic!("{s}: {t}"));
        assert!(at("invoices") < at("لأخي") && at("sister") < at("louder") && at("louder") < at("Print the plan"));
        assert!(t.contains("Done: run: lp /home/sam/plan.pdf") && !t.contains("before that 30 percent") && t.contains("yesterday "), "{t}");
        // Never more than there is room for, and one that is enormous does not push out the rest.
        let mut many = several();
        many.extend((0..40).map(|i| line(NOW - HOUR, &format!("Request {i} {}", "word ".repeat(50)), &["step"; 60], "Done.")));
        many.push(line(NOW, &"long ".repeat(9000), &["step"], &"answer ".repeat(9000)));
        let t = newest(&many, NOW);
        assert!(tokens(&t) <= ROOM + 100 && t.contains("Request 39") && t.contains("long long"), "{}", tokens(&t));
        assert_eq!(newest(&[Line { end: End::Declined, ..line(NOW, "Something bad", &[], "") }], NOW), "");
    }

    #[test]
    fn requests_are_found_by_words_in_every_spelling() {
        let all = several();
        let found = |words: &str| recall(&all, &Search { words: words.into(), ..Search::default() }, NOW);
        for words in ["ملاحظه اخي", "الملاحظة لأخي", "مُلاحظة أخى", "الساعه 8"] { let t = found(words); assert!(t.contains("إلى أخي.txt") && !t.contains("sister") && !t.contains("louder"), "{words}: {t}"); }
        assert!(found("invoice").contains("/office/invoices") && found("NOTES sister").contains("Note for my sister.txt"));
        // The word that says something counts more than the one that is everywhere.
        let t = found("the plan");
        assert!(t.contains("plan.pdf") && !t.contains("invoices"), "{t}");
        assert!(found("elephant").starts_with("Nothing was found. The record begins "), "{}", found("elephant"));
        assert_eq!(recall(&[], &Search::default(), NOW), "Nothing was found.");
    }

    #[test]
    fn requests_are_found_by_days() {
        let all = several();
        let day = local(NOW - 25 * HOUR).unwrap().date();
        let t = recall(&all, &Search { from: Some(day), to: Some(day), ..Search::default() }, NOW);
        assert!(t.contains("sister") && !t.contains("louder") && !t.contains("invoices"), "{t}");
        let t = recall(&all, &Search { from: Some(day), words: "note".into(), ..Search::default() }, NOW);
        assert!(t.contains("sister") && !t.contains("Print"), "{t}");
        // Many of them are not all told, and the model knows that.
        let many: Vec<Line> = (0..200).map(|i| line(NOW - i * HOUR / 100, &format!("Request {i}"), &["open a"], "Yes.")).collect();
        let t = recall(&many, &Search { words: "request".into(), ..Search::default() }, NOW);
        assert!(t.starts_with("20 of 200, ") && tokens(&t) < FOUND_ROOM + 200, "{t}");
    }

    #[test]
    fn old_lines_go_and_a_full_file_gets_smaller() {
        let mut all = several();
        assert_eq!(thinned(&all, 1000, NOW), None);
        all.insert(0, line(NOW - 91 * 24 * HOUR, "Old", &[], ""));
        assert_eq!(thinned(&all, 1000, NOW).unwrap(), several());
        let many: Vec<Line> = (0..5000).map(|i| line(NOW, &format!("{i} {}", "x".repeat(900)), &[], "")).collect();
        let stay = thinned(&many, LARGEST + 1, NOW).unwrap();
        assert!(stay.len() > 2500 && stay.len() < 3500 && stay.last() == many.last());
    }

    #[test]
    fn half_a_line_is_left_out() {
        let path = std::env::temp_dir().join(format!("dive-diary-{}", std::process::id()));
        let text: String = several().iter().map(|l| serde_json::to_string(l).unwrap() + "\n").collect();
        std::fs::write(&path, format!("{text}{{\"n\":7,\"asked\":\"Wri")).unwrap();
        assert_eq!(read(&path, None), several());
        // Only the end of the file.
        let last = serde_json::to_string(&several()[4]).unwrap().len() as u64;
        std::fs::write(&path, &text).unwrap();
        assert_eq!((read(&path, Some(last + 1)).len(), read(&path, Some(last)).len(), read(&path, Some(1 << 30)).len()), (1, 0, 5));
        std::fs::remove_file(&path).unwrap();
        assert!(read(&path, None).is_empty());
    }

    #[test]
    fn a_search_takes_no_noticeable_time() {
        let many: Vec<Line> = (0..9000).map(|i| line(NOW - i * HOUR / 9, &format!("Request {i} about the letters in folder {}", i % 77), &["write \"some text\" into \"Text\" in \"Letters\" (mousepad)", "press the keys Ctrl+S"], "It is written.")).collect();
        let start = std::time::Instant::now();
        assert!(recall(&many, &Search { words: "letters folder 13".into(), ..Search::default() }, NOW).contains("folder 13"));
        // This is a build without optimisation, on a computer where others work as well.
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}
