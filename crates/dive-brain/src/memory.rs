//! What this computer remembers when a conversation ends. See docs/MEMORY.md.
//!
//! One `Memory` serves every device that comes. Its files belong to one program at a time: another one that runs beside it keeps its record for itself.

use std::{fs::{self, File}, path::{Path, PathBuf}, sync::{Arc, Mutex, MutexGuard}, time::{Duration, SystemTime, UNIX_EPOCH}};

use dive_proto::{By, NoNote, Note};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{diary::{self, Line, Search, when}, disk, job::{End, Job, cut}, notes::{self, Notes}, spoken::Veil};

const JOBS: &str = "job.json";
/// Whoever holds this one writes the record of the jobs. The system lets go of it when the program ends, however that happens.
const JOBS_LOCK: &str = "job.lock";
const DIARY: &str = "diary.jsonl";
const NOTES: &str = "notes.json";
/// Held for a moment by whoever changes the diary or the notes. Several programs can do that.
const SHORT_LOCK: &str = "memory.lock";
/// So long one waits for another one there.
const TURN: Duration = Duration::from_secs(2);
/// The newest lines are within so much of its end.
const TAIL: u64 = 256 * 1024;
/// The clock of a computer can be wrong. No request is older than this program.
const RELEASED: u64 = 1_798_502_400_000;
/// A job that nobody comes back to is over after so many other requests, or after a day.
const OTHERS: u32 = 3;
const DAY: u64 = 24 * 3_600_000;
/// So long the record of a request that is over waits for somebody who looks over it. After that only its words stay.
const UNSEEN: u64 = 2 * DAY;

/// Milliseconds since 1970.
pub(crate) fn time() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

#[derive(Default)]
pub struct Memory {
    state: Mutex<State>,
    /// Held while files are written, so that the newest is written last. The state is free meanwhile.
    disk: Mutex<()>,
    /// Lies over every text on its way to a file. The state itself has the real words, so that a request can go on with them until the program ends.
    veil: Mutex<Veil>,
}

#[derive(Default)]
struct State {
    /// Without it everything is forgotten when the program ends.
    dir: Option<PathBuf>,
    /// Shows that the jobs on the disk are ours.
    ours: Option<File>,
    /// The highest number that was given to a request.
    last: u64,
    /// The jobs that are running or were interrupted, the oldest first.
    jobs: Vec<Job>,
    /// The numbers of those that run in this program.
    running: Vec<u64>,
    /// The file with them was there the last time. When it is gone, somebody wants them to be forgotten.
    there: bool,
    /// The diary and the notes, when there is no folder for them.
    lines: Vec<Line>,
    notes: Notes,
    /// Nothing is written then, and nothing of it is told.
    off: bool,
    /// Grows when everything was forgotten, and with the switch. What an older conversation knows from here no longer counts.
    era: u64,
}

/// What the user sees of it: the switch, the notes, how many requests there are and when the oldest one was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page { pub on: bool, pub notes: Vec<Note>, pub requests: u64, pub since: Option<u64> }

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Jobs { jobs: Vec<Job> }

/// A request that is being carried out. When it goes away without an end, for example because of a mistake in this program, its record stays as one that
/// has failed.
pub(crate) struct Running { pub memory: Arc<Memory>, pub n: u64 }

impl Running {
    /// It was only a guess.
    pub fn withdraw(self) { lock(&self.memory.state).running.retain(|n| *n != self.n); }

    /// One that was interrupted stays with its record, as long as somebody can come back to it. Everything else becomes a line of the diary, with nothing but its
    /// words when it is not `fine`. What the model did not want to do does not come back.
    pub fn end(self, job: Job, fine: bool) {
        // Nobody can forget it halfway.
        let turn = lock(&self.memory.disk);
        // Not when it was forgotten meanwhile, or when nothing is to be written any more.
        let Some(era) = self.memory.goes_on(self.n) else { return };
        let (mut over, done) = (Vec::new(), is_past(&job));
        if done {
            // A long text is cut for a line, and half a password is not known again.
            let job = job.veiled(&mut lock(&self.memory.veil));
            let line = if job.forgets { Line::hushed(&job).filter(|_| fine) } else { Some(if fine { Line::of(&job) } else { Line::bare(&job) }) };
            if let Some(l) = line { self.memory.append(&turn, l, job.answered, era); }
        }
        self.memory.change_now(&turn, |s| {
            s.running.retain(|n| *n != self.n);
            s.jobs.retain(|j| j.n != self.n && Some(j.n) != job.follows);
            // Without an answer, for example without a network, nobody has turned to something else.
            if job.answered { for j in s.jobs.iter_mut().filter(|j| j.n < self.n && !s.running.contains(&j.n)) { j.others += 1; } }
            // The same words again, and nothing was done with the first ones.
            s.jobs.retain(|j| s.running.contains(&j.n) || !j.steps.is_empty() || j.asked != job.asked);
            if !done { s.jobs.push(job); }
            over = s.give_up();
            true
        });
        self.memory.write_lines(&turn, &over, era);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if !lock(&self.memory.state).running.contains(&self.n) { return; }
        self.memory.change(|s| {
            s.running.retain(|n| *n != self.n);
            // One that has ended was only waiting for its line.
            for j in s.jobs.iter_mut().filter(|j| j.n == self.n) { if j.end == End::Running { j.end = End::Failed; } j.raw = true; }
            true
        });
    }
}

/// A file that cannot be read counts as empty, so that the program always goes on. It is set aside for whoever wants to know why.
fn load<T: Default + for<'a> Deserialize<'a>>(path: &Path) -> T {
    let Ok(text) = fs::read(path) else { return T::default() };
    serde_json::from_slice(&text).unwrap_or_else(|_| { let _ = fs::rename(path, path.with_extension("broken")); T::default() })
}

/// Nothing of it is left to be done, or nobody comes back to it any more. The age says nothing when the clock was wrong at its beginning.
fn is_past(j: &Job) -> bool { j.is_over() || j.others >= OTHERS || j.at >= RELEASED && time().saturating_sub(j.at) >= DAY }

impl State {
    /// Takes over the jobs on the disk as soon as no other program has them. Whatever runs there according to the file has broken off, because the
    /// program that ran it is gone. One that was over only waits for somebody who looks over it.
    fn take_over(&mut self) {
        let Some(dir) = self.dir.as_ref().filter(|_| self.ours.is_none() && !self.off) else { return };
        self.ours = disk::lock(&dir.join(JOBS_LOCK), Duration::ZERO);
        if self.ours.is_none() { return; }
        self.there = dir.join(JOBS).exists();
        let mut old = load::<Jobs>(&dir.join(JOBS)).jobs;
        for j in &mut old {
            if j.end == End::Running { (j.end, j.raw) = (if j.went_down() { End::Done } else { End::Restart }, true); }
            j.raw |= j.is_over();
        }
        self.last = old.iter().map(|j| j.n).fold(self.last, u64::max);
        old.append(&mut self.jobs);
        self.jobs = old;
    }

    /// Lets go of the jobs that are past. One that nobody has looked over yet stays a while longer.
    fn give_up(&mut self) -> Vec<Job> {
        let (now, running) = (time(), &self.running);
        self.jobs.extract_if(.., |j| !running.contains(&j.n) && is_past(j) && (!j.raw || now.saturating_sub(j.at) >= UNSEEN)).collect()
    }

    /// Somebody has deleted the file, for example another program that was told to forget everything.
    fn see(&mut self) {
        if !self.there || self.dir.as_ref().is_some_and(|d| d.join(JOBS).exists()) { return; }
        self.there = false;
        self.jobs.retain(|j| self.running.contains(&j.n));
    }

    /// The requests that have ended in some way. The line of one that is over can still be on its way into the diary.
    fn resting(&self) -> impl Iterator<Item = &Job> { self.jobs.iter().filter(|j| j.end != End::Running || !self.running.contains(&j.n)) }

    /// What has to be written, and where to. `None` when the files are not ours.
    fn file(&self) -> Option<(PathBuf, Vec<Job>)> { Some((self.dir.as_ref().filter(|_| self.ours.is_some())?.join(JOBS), self.jobs.clone())) }
}

impl Memory {
    /// Without files.
    pub fn nowhere() -> Self { Self::default() }

    /// The memory in this folder, which has to be there. `on` is the switch.
    pub fn open(dir: &Path, on: bool) -> Self {
        let mut state = State { dir: Some(dir.into()), off: !on, ..State::default() };
        state.take_over();
        Self { state: Mutex::new(state), ..Self::default() }
    }

    pub fn is_on(&self) -> bool { !lock(&self.state).off }

    /// This is a secret for sure, for example because it was typed into a password field.
    pub(crate) fn hides(&self, secret: &str) { lock(&self.veil).knows(secret); }

    /// A copy of this without any secret, for another file.
    pub fn veiled(&self, v: &Value) -> Value { lock(&self.veil).value(v) }

    pub(crate) fn era(&self) -> u64 { lock(&self.state).era }

    /// While it is off nothing is written, and nothing of it is told. What is there already stays.
    pub fn switch(&self, on: bool) {
        self.change(|s| {
            if s.off != on { return false; }
            (s.off, s.era) = (!on, s.era + 1);
            // They go on, but nobody writes down how. So what stands there would be out of date.
            if !on { let running = std::mem::take(&mut s.running); s.jobs.retain(|j| !running.contains(&j.n)); }
            true
        });
    }

    /// Forgets everything. What runs goes on, but nothing more of it is written. `false` when something could not be deleted.
    pub fn clear(&self) -> bool {
        let _turn = lock(&self.disk);
        let dir = { let mut s = lock(&self.state); (s.jobs, s.running, s.lines, s.notes, s.there, s.era) = (Vec::new(), Vec::new(), Vec::new(), Notes::default(), false, s.era + 1); s.dir.clone() };
        let Some(dir) = dir else { return true };
        let _others = disk::lock(&dir.join(SHORT_LOCK), TURN);
        // Also what a power cut or a mistake has left beside them.
        [JOBS, DIARY, NOTES].iter().map(|n| dir.join(n)).flat_map(|p| [p.with_extension("new"), p.with_extension("broken"), p]).fold(true, |all, p| disk::remove(&p) && all)
    }

    /// What the user sees of it, also while it is off.
    pub fn page(&self) -> Page {
        let (lines, notes) = (self.lines(None), self.notes());
        let s = lock(&self.state);
        let at: Vec<u64> = lines.iter().map(|l| l.at).chain(s.resting().map(|j| j.at)).collect();
        Page { on: !s.off, notes, requests: at.len() as u64, since: at.into_iter().min() }
    }

    pub(crate) fn notes(&self) -> Vec<Note> { match self.path(NOTES) { Some(p) => load::<Notes>(&p).notes, None => lock(&self.state).notes.notes.clone() } }

    /// Changes the notes while nobody else does. `None` when the disk does not take it.
    fn on_notes<T>(&self, f: impl FnOnce(&mut Notes) -> T) -> Option<T> {
        let _turn = lock(&self.disk);
        let Some(path) = self.path(NOTES) else { return Some(f(&mut lock(&self.state).notes)) };
        let _others = self.path(SHORT_LOCK).and_then(|p| disk::lock(&p, TURN));
        let mut notes: Notes = load(&path);
        let before = notes.clone();
        let said = f(&mut notes);
        if notes != before { disk::replace(&path, &serde_json::to_vec(&notes).ok()?).ok()?; }
        Some(said)
    }

    /// Writes a note, in the place of number `n` when that one is still there. The error says why not, and `None` that the disk does not take it.
    pub fn write_note(&self, n: Option<u64>, text: &str, by: By) -> Result<Note, Option<NoNote>> {
        let text = notes::sentence(text);
        if lock(&self.veil).over(&text) != text { return Err(Some(NoNote::Secret)); }
        self.on_notes(|all| all.write(n, &text, by, time())).ok_or(None)?.map_err(Some)
    }

    /// Whether it was there.
    pub fn delete_note(&self, n: u64) -> bool { self.on_notes(|all| all.delete(n)).unwrap_or(false) }

    /// Deletes an earlier request with everything that was written about it, the newest one when nobody says which. Returns when that was and its words.
    pub(crate) fn forget_request(&self, n: Option<u64>) -> Option<String> {
        let (turn, now) = (lock(&self.disk), time());
        let line = self.lines(None).into_iter().rfind(|l| n.is_none_or(|n| l.n == n));
        // One that was interrupted is not in the diary yet, and has no number that anybody knows.
        let job = lock(&self.state).resting().max_by_key(|j| j.n).filter(|j| n.is_none() && line.as_ref().is_none_or(|l| l.at <= j.at)).cloned();
        let (at, asked) = job.as_ref().map(|j| (j.at, &j.asked)).or(line.as_ref().map(|l| (l.at, &l.asked)))?;
        let gone = format!("{}: \"{}\"", when(at, now), cut(asked, 100));
        // Whoever is about to write its line finds that there is nothing to write any more.
        if let Some(j) = &job { self.change_now(&turn, |s| { s.jobs.retain(|o| o.n != j.n); s.running.retain(|n| *n != j.n); true }); return Some(gone); }
        let Some(path) = self.path(DIARY) else { let mut s = lock(&self.state); s.lines.retain(|l| Some(l.n) != line.as_ref().map(|l| l.n)); return Some(gone) };
        let _others = self.path(SHORT_LOCK).and_then(|p| disk::lock(&p, TURN));
        let stay: Vec<Line> = diary::read(&path, None).into_iter().filter(|l| Some(l.n) != line.as_ref().map(|l| l.n)).collect();
        disk::replace(&path, &diary::written(&stay)).ok().map(|()| gone)
    }

    /// In which era this request runs. `None` when nothing of it is to be written.
    fn goes_on(&self, n: u64) -> Option<u64> { let s = lock(&self.state); (!s.off && s.running.contains(&n)).then_some(s.era) }

    /// The lines of jobs that are past.
    fn write_lines(&self, turn: &MutexGuard<()>, past: &[Job], era: u64) { for j in past { self.append(turn, if j.raw { Line::bare(j) } else { Line::of(j) }, false, era); } }

    fn path(&self, name: &str) -> Option<PathBuf> { lock(&self.state).dir.as_ref().map(|d| d.join(name)) }

    /// Writes a line of the diary. `sure` when the service has answered: with a clock that is wrong by months nobody could have reached it, so then the clock
    /// may decide which lines are too old. `era` is the one that it comes from.
    fn append(&self, _turn: &MutexGuard<()>, mut line: Line, sure: bool, era: u64) {
        line = line.veiled(&mut lock(&self.veil));
        if self.era() != era { return; }
        let Some(path) = self.path(DIARY) else { let mut s = lock(&self.state); line.n = s.lines.last().map_or(1, |l| l.n + 1); s.lines.push(line); return };
        let _others = self.path(SHORT_LOCK).and_then(|p| disk::lock(&p, TURN));
        let mut before = diary::read(&path, Some(TAIL));
        if before.is_empty() { before = diary::read(&path, None); }
        // It was written already, and then the program has ended before it could note that.
        if before.iter().any(|l| l.at == line.at && l.asked == line.asked) { return; }
        let (now, last) = (time().max(RELEASED), before.last());
        if line.at < RELEASED || line.at > now + DAY { line.at = last.map_or(now, |l| if time() < RELEASED { l.at.max(RELEASED) } else { now }); }
        line.n = last.map_or(1, |l| l.n + 1);
        let Ok(text) = serde_json::to_vec(&line) else { return };
        let _ = disk::add_line(&path, &text);
        // Nobody waits for this, the answer is out already.
        let size = fs::metadata(&path).map_or(0, |m| m.len());
        if !sure || size <= diary::LARGEST && !diary::first(&path).is_some_and(|l| l.is_old(now)) { return; }
        if let Some(stay) = diary::thinned(&diary::read(&path, None), size, now) {
            let _ = disk::replace(&path, &diary::written(&stay));
        }
    }

    /// The lines of the diary in the order of time, all of them or only the newest.
    fn lines(&self, bytes: Option<u64>) -> Vec<Line> {
        let mut all = match self.path(DIARY) { Some(p) => diary::read(&p, bytes), None => lock(&self.state).lines.clone() };
        // The clock was ahead when these were written. Whatever stands behind them is younger.
        let now = time();
        let mut next = now;
        for l in all.iter_mut().rev() { if l.at > now { l.at = next; } next = l.at; }
        // One that has waited for its end for a while stands behind younger ones.
        all.sort_by_key(|l| l.at);
        all
    }

    /// What a new conversation begins with.
    pub(crate) fn story(&self) -> String {
        // The line of the last one can still be on its way, or wait for somebody who looks over it. Until then its words have to do.
        let past: Vec<Line> = lock(&self.state).jobs.iter().filter(|j| j.end != End::Running && !j.forgets && (j.is_over() || j.raw && is_past(j))).map(Line::bare).collect();
        let mut lines = self.lines(Some(TAIL));
        for p in past { if !lines.iter().any(|l| l.at == p.at) { lines.push(p); } }
        let requests = diary::newest(&lines, time());
        if requests.is_empty() { String::new() } else { format!("Earlier requests, the newest last:\n{requests}") }
    }

    pub(crate) fn recall(&self, search: &Search) -> String { diary::recall(&self.lines(None), search, time()) }

    /// Changes the state, and writes it when `f` says so. When this returns, it survives a power cut.
    fn change(&self, f: impl FnOnce(&mut State) -> bool) { self.change_now(&lock(&self.disk), f); }

    fn change_now(&self, _turn: &MutexGuard<()>, f: impl FnOnce(&mut State) -> bool) {
        let file = { let mut s = lock(&self.state); if !f(&mut s) { return; } s.file() };
        let Some((path, jobs)) = file else { return };
        let jobs = { let mut veil = lock(&self.veil); veil.whole(|v| jobs.iter().map(|j| j.veiled(v)).collect()) };
        let Ok(text) = serde_json::to_vec(&Jobs { jobs }) else { return };
        // Without the disk the work goes on, only a restart would lose it.
        if disk::replace(&path, &text).is_ok() { lock(&self.state).there = true; }
    }

    /// Gets ready for a request and gives it its number. Nothing of the request itself is written, it can still be withdrawn.
    pub(crate) fn begin(memory: &Arc<Self>) -> Running {
        let (n, past, era) = {
            let mut s = lock(&memory.state);
            s.see();
            s.take_over();
            let past = s.give_up();
            s.last += 1;
            let n = s.last;
            s.running.push(n);
            (n, past, s.era)
        };
        if !past.is_empty() { let turn = lock(&memory.disk); memory.write_lines(&turn, &past, era); memory.change_now(&turn, |_| true); }
        Running { memory: memory.clone(), n }
    }

    /// The jobs that wait for the user to come back to them, the oldest first.
    pub(crate) fn waiting(&self) -> Vec<Job> {
        let s = lock(&self.state);
        s.jobs.iter().filter(|j| !s.running.contains(&j.n) && !is_past(j)).cloned().collect()
    }

    /// Requests that are past, and nobody could look over their records before the program ended. Whoever takes them does that and writes their lines.
    pub(crate) fn unseen(memory: &Arc<Self>) -> Vec<(Running, Job)> {
        let mut s = lock(&memory.state);
        s.take_over();
        if s.off { return Vec::new(); }
        let all: Vec<Job> = s.jobs.iter().filter(|j| j.raw && !s.running.contains(&j.n) && is_past(j)).cloned().collect();
        s.running.extend(all.iter().map(|j| j.n));
        all.into_iter().map(|j| (Running { memory: memory.clone(), n: j.n }, j)).collect()
    }

    /// Somebody has looked over the record of an interrupted request, and this is what may stay of it. Too late when it goes on already.
    pub(crate) fn looked_over(&self, stays: Job) {
        self.change(|s| {
            let Some(j) = s.jobs.iter_mut().find(|j| j.n == stays.n && j.raw) else { return false };
            *j = Job { others: j.others, ..stays };
            true
        });
    }

    /// Keeps the record of a running request.
    pub(crate) fn keep(&self, job: Job) {
        let job = job.hushed();
        self.change(|s| {
            // This one was on its way for longer than a newer one, or than the end.
            if s.off || !s.running.contains(&job.n) || s.jobs.iter().any(|j| j.n == job.n && j.turn >= job.turn) { return false; }
            s.jobs.retain(|j| j.n != job.n && Some(j.n) != job.follows);
            s.jobs.push(job);
            true
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::job::Step;

    /// An empty folder that goes away with the test.
    pub struct Folder(pub PathBuf);
    impl Folder {
        pub fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("dive-memory-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        pub fn jobs(&self) -> Vec<Job> { fs::read(self.0.join(JOBS)).map(|t| serde_json::from_slice::<Jobs>(&t).unwrap().jobs).unwrap_or_default() }
    }
    impl Drop for Folder { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

    fn add(m: &Memory, line: Line, sure: bool) { m.append(&lock(&m.disk), line, sure, 0); }

    fn begun(m: &Arc<Memory>, asked: &str) -> (Running, Job) { let r = Memory::begin(m); let n = r.n; (r, Job::new(n, time(), "Deck", asked)) }

    #[test]
    fn an_older_record_never_takes_the_place_of_a_newer_one() {
        let dir = Folder::new("turns");
        let m = Arc::new(Memory::open(&dir.0, true));
        let (running, mut j) = begun(&m, "Write the table");
        j.begins("open a".into(), false);
        let old = j.clone();
        j.ends(true, String::new(), "what a file says".into());
        m.keep(j.clone());
        m.keep(old.clone());
        assert_eq!(dir.jobs()[0].steps, [Step { did: "open a".into(), ok: Some(true), ..Step::default() }]);
        j.end = End::Done;
        running.end(j, true);
        // It was still on its way when the request ended.
        m.keep(old);
        assert!(dir.jobs().is_empty());
        // Nothing is written for a request that was withdrawn.
        let (running, guess) = begun(&m, "Open the");
        running.withdraw();
        m.keep(guess);
        assert!(dir.jobs().is_empty());
    }

    #[test]
    fn what_was_running_when_the_program_ended_is_found_again() {
        let dir = Folder::new("restart");
        let first = Arc::new(Memory::open(&dir.0, true));
        let (running, mut j) = begun(&first, "Write the table");
        j.begins("open a".into(), false);
        first.keep(j);
        // Another program beside it leaves the file alone, and the job as well.
        let beside = Arc::new(Memory::open(&dir.0, true));
        let (other, own) = begun(&beside, "Something else");
        beside.keep(own);
        assert_eq!((dir.jobs().len(), dir.jobs()[0].asked.as_str(), lock(&beside.state).jobs.len()), (1, "Write the table", 1));
        // The first one is gone without a last word.
        lock(&first.state).ours = None;
        let (next, _) = begun(&beside, "Go on");
        let jobs: Vec<_> = lock(&beside.state).jobs.iter().map(|j| (j.asked.clone(), j.end)).collect();
        assert_eq!(jobs, [("Write the table".into(), End::Restart), ("Something else".into(), End::Running)]);
        assert!(next.n > 1);
        drop((running, other));
    }

    #[test]
    fn a_request_that_breaks_down_stays_as_one_that_failed() {
        let dir = Folder::new("breaks");
        let m = Arc::new(Memory::open(&dir.0, true));
        let (running, mut j) = begun(&m, "Write the table");
        j.begins("open a".into(), false);
        m.keep(j.clone());
        drop(running);
        assert_eq!((dir.jobs()[0].end, dir.jobs()[0].steps.len()), (End::Failed, 1));
        // What was still on its way does not wake it up again.
        j.ends(true, String::new(), String::new());
        m.keep(j);
        assert_eq!((dir.jobs()[0].end, dir.jobs()[0].steps[0].ok), (End::Failed, None));
    }

    fn diary(dir: &Folder) -> Vec<Line> { diary::read(&dir.0.join(DIARY), None) }

    #[test]
    fn a_request_that_is_over_becomes_a_line() {
        let dir = Folder::new("lines");
        let m = Arc::new(Memory::open(&dir.0, true));
        for (asked, end, fine) in [("Write a note", End::Done, true), ("Read the page", End::Done, false), ("Do something bad", End::Declined, true)] {
            let (running, mut j) = begun(&m, asked);
            j.begins("open the note".into(), false);
            j.ends(true, String::new(), "what it says".into());
            j.adds("In blue.");
            (j.end, j.answer) = (end, "It is there.".into());
            running.end(j, fine);
        }
        let all = diary(&dir);
        assert_eq!(all.iter().map(|l| (l.n, l.asked.as_str(), l.added.len(), l.did.len(), l.said.as_str(), l.left_out)).collect::<Vec<_>>(),
            [(1, "Write a note", 1, 1, "It is there.", false), (2, "Read the page", 1, 0, "", true), (3, "Do something bad", 1, 1, "It is there.", false)]);
        assert!(!fs::read_to_string(dir.0.join(DIARY)).unwrap().contains("what it says"));
        let story = m.story();
        assert!(story.contains("Write a note") && story.contains("Read the page") && !story.contains("bad"), "{story}");
        // The next program goes on counting.
        drop(m);
        let m = Arc::new(Memory::open(&dir.0, true));
        let (running, mut j) = begun(&m, "Close it");
        j.end = End::Done;
        running.end(j, true);
        assert_eq!(diary(&dir).last().map(|l| l.n), Some(4));
    }

    #[test]
    fn a_request_that_ended_together_with_the_program_waits_for_somebody_who_looks_over_it() {
        let dir = Folder::new("unseen");
        let ended = |ago: u64| Job { end: End::Done, steps: vec![Step { did: "open the page".into(), ok: Some(true), ..Step::default() }], ..Job::new(7, time() - ago, "Deck", "Read the page") };
        let file = |j: Job| fs::write(dir.0.join(JOBS), serde_json::to_vec(&Jobs { jobs: vec![j] }).unwrap()).unwrap();
        let j = ended(5000);
        // The second time its line was written, and the power went before the record could follow.
        for _ in 0..2 {
            file(j.clone());
            let m = Arc::new(Memory::open(&dir.0, true));
            // It is no interrupted one. Until somebody has looked, only its words are told.
            assert!(m.waiting().is_empty() && lock(&m.state).last == 7 && m.page().requests >= 1);
            assert!(m.story().contains("Read the page") && (m.story().contains("What came of it is left out") || diary(&dir).len() == 1), "{}", m.story());
            // Nobody has an answer at first.
            assert!(Memory::unseen(&m)[0].1.raw && dir.jobs().len() == 1);
            let (running, j) = Memory::unseen(&m).pop().unwrap();
            assert!(Memory::unseen(&m).is_empty());
            running.end(j, true);
            assert!(dir.jobs().is_empty() && Memory::unseen(&m).is_empty());
        }
        assert_eq!(diary(&dir).iter().map(|l| (l.asked.as_str(), l.did.len(), l.left_out)).collect::<Vec<_>>(), [("Read the page", 1, false)]);
        // For two days nobody could look.
        file(ended(UNSEEN + 1000));
        let m = Arc::new(Memory::open(&dir.0, true));
        begun(&m, "Hello").0.withdraw();
        assert_eq!((diary(&dir).last().map(|l| (l.did.len(), l.left_out)), dir.jobs().len()), (Some((0, true)), 0));
    }

    #[test]
    fn a_clock_that_is_wrong_does_no_harm() {
        let dir = Folder::new("clock");
        let m = Memory::open(&dir.0, true);
        let line = |at: u64, asked: &str| Line { at, asked: asked.into(), ..Line::default() };
        // In 1970, and far ahead.
        for (at, asked) in [(5000, "one"), (time() + 400 * DAY, "two")] { add(&m, line(at, asked), true); }
        assert!(diary(&dir).iter().all(|l| l.at.abs_diff(time().max(RELEASED)) < 60_000), "{:?}", diary(&dir));
        // Some days ahead nobody notices it before the clock is right again.
        let days = |n: u64| time() + n * DAY;
        fs::write(dir.0.join(DIARY), [line(time() - DAY, "a"), line(days(9), "b"), line(days(10), "c"), line(time() - 1000, "d"), line(days(9), "e")].map(|l| serde_json::to_string(&l).unwrap() + "\n").concat()).unwrap();
        let all = m.lines(None);
        assert_eq!(all.iter().map(|l| l.asked.as_str()).collect::<String>(), "abcde");
        assert!(all.windows(2).all(|w| w[0].at <= w[1].at) && all[4].at <= time());
        assert!(m.story().contains("today") && !m.story().contains("unknown"));
    }

    #[test]
    fn old_lines_go_when_the_clock_can_be_trusted() {
        let dir = Folder::new("old");
        let m = Memory::open(&dir.0, true);
        let line = |days: u64, asked: &str| Line { at: time() - days * DAY, asked: asked.into(), n: days, ..Line::default() };
        let write = || fs::write(dir.0.join(DIARY), [line(200, "a"), line(91, "b"), line(89, "c")].map(|l| serde_json::to_string(&l).unwrap() + "\n").concat()).unwrap();
        for (sure, stay) in [(false, "abcd"), (true, "cd")] {
            write();
            add(&m, line(0, "d"), sure);
            assert_eq!(diary(&dir).iter().map(|l| l.asked.as_str()).collect::<String>(), stay);
        }
        // Too much of it goes as well, the oldest first.
        let much = |i: u64| Line { said: "x".repeat(1900), at: time() - 50 * DAY + i, asked: format!("n{i}"), ..Line::default() };
        fs::write(dir.0.join(DIARY), (0..2100).map(|i| serde_json::to_string(&much(i)).unwrap() + "\n").collect::<String>()).unwrap();
        add(&m, line(0, "d"), true);
        let (size, all) = (fs::metadata(dir.0.join(DIARY)).unwrap().len(), diary(&dir));
        assert!(size > 2_900_000 && size <= 3_000_000 && all.last().is_some_and(|l| l.asked == "d") && all[0].asked != "n0", "{size}");
    }

    /// Runs a request to its end.
    fn over(m: &Arc<Memory>, asked: &str, end: End, change: impl FnOnce(&mut Job)) {
        let (running, mut j) = begun(m, asked);
        j.begins(format!("open {asked}"), false);
        j.ends(true, String::new(), String::new());
        m.keep(j.clone());
        change(&mut j);
        (j.end, j.turn) = (end, j.turn + 1);
        running.end(j, true);
    }

    /// Everything that stands in the folder.
    fn files(dir: &Folder) -> String { fs::read_dir(&dir.0).unwrap().filter_map(|f| fs::read_to_string(f.unwrap().path()).ok()).collect() }

    #[test]
    fn everything_can_be_forgotten() {
        let dir = Folder::new("clear");
        let m = Arc::new(Memory::open(&dir.0, true));
        over(&m, "secret one", End::Done, |_| {});
        over(&m, "secret two", End::Stopped, |_| {});
        m.write_note(None, "secret three", By::Orion).unwrap();
        fs::write(dir.0.join("notes.new"), "secret four").unwrap();
        fs::write(dir.0.join("job.broken"), "secret five").unwrap();
        let (running, mut j) = begun(&m, "secret six");
        m.keep(j.clone());
        let page = m.page();
        assert_eq!((page.on, page.notes.len(), page.requests), (true, 1, 2));
        assert!(page.since.is_some_and(|s| time() - s < 60_000));
        assert!(m.clear());
        assert_eq!(files(&dir), "");
        assert_eq!((m.page(), m.waiting().len(), m.story().as_str()), (Page { on: true, ..Page::default() }, 0, ""));
        // What was running goes on, but nobody finds anything of it.
        j.begins("open the secret".into(), false);
        m.keep(j.clone());
        j.end = End::Done;
        running.end(j, true);
        assert_eq!(files(&dir), "");
        // The next one is kept again.
        over(&m, "another one", End::Done, |_| {});
        assert_eq!((diary(&dir).len(), m.page().requests), (1, 1));
    }

    #[test]
    fn nothing_is_written_while_it_is_switched_off() {
        let dir = Folder::new("off");
        let m = Arc::new(Memory::open(&dir.0, true));
        over(&m, "one", End::Stopped, |_| {});
        let (running, j) = begun(&m, "two");
        m.keep(j.clone());
        let era = m.era();
        m.switch(true);
        assert_eq!((m.era(), dir.jobs().len()), (era, 2));
        m.switch(false);
        // It would be out of date when it is switched on again.
        assert_eq!((m.era(), m.is_on(), dir.jobs().iter().map(|j| j.asked.as_str()).collect::<Vec<_>>()), (era + 1, false, vec!["one"]));
        let before = files(&dir);
        m.keep(Job { turn: 9, ..j.clone() });
        running.end(Job { turn: 10, end: End::Done, ..j }, true);
        assert_eq!(files(&dir), before);
        // What is there can still be seen and deleted by hand.
        assert_eq!((m.page().on, m.page().requests), (false, 1));
        drop(m);
        let m = Arc::new(Memory::open(&dir.0, false));
        assert_eq!((m.is_on(), m.waiting().len(), files(&dir)), (false, 0, before));
        m.switch(true);
        let (running, _) = begun(&m, "three");
        assert_eq!(m.waiting().iter().map(|j| (j.asked.as_str(), j.end)).collect::<Vec<_>>(), [("one", End::Stopped)]);
        running.withdraw();
    }

    #[test]
    fn a_single_request_can_be_forgotten() {
        let dir = Folder::new("one");
        let m = Arc::new(Memory::open(&dir.0, true));
        for asked in ["one", "two", "three"] { over(&m, asked, End::Done, |_| {}); }
        over(&m, "four", End::Stopped, |_| {});
        // The newest one waits, so it has no line yet.
        assert!(m.forget_request(None).is_some_and(|w| w.starts_with("today") && w.ends_with("\"four\"")) && dir.jobs().is_empty());
        assert!(m.forget_request(Some(2)).is_some_and(|w| w.contains("two")) && m.forget_request(Some(2)).is_none());
        assert!(m.forget_request(None).is_some_and(|w| w.contains("three")));
        assert_eq!(diary(&dir).iter().map(|l| (l.n, l.asked.as_str())).collect::<Vec<_>>(), [(1, "one")]);
        assert!(!files(&dir).contains("two") && !files(&dir).contains("three") && !files(&dir).contains("four"));
    }

    #[test]
    fn a_request_can_be_forgotten_before_its_line_is_written() {
        let dir = Folder::new("early");
        let m = Arc::new(Memory::open(&dir.0, true));
        over(&m, "one", End::Done, |_| {});
        let (running, mut j) = begun(&m, "secret");
        (j.end, j.turn) = (End::Done, 1);
        m.keep(j.clone());
        // It has ended, and somebody still looks over it.
        assert_eq!((m.page().requests, m.waiting().len()), (2, 0));
        assert!(m.forget_request(None).unwrap().contains("secret"));
        running.end(j, true);
        assert!(!files(&dir).contains("secret") && m.page().requests == 1, "{}", files(&dir));
        // The next one is really the next one.
        assert!(m.forget_request(None).unwrap().contains("one") && m.forget_request(None).is_none());
    }

    #[test]
    fn a_request_that_forgets_something_does_not_say_what() {
        let dir = Folder::new("hush");
        let m = Arc::new(Memory::open(&dir.0, true));
        for (end, steps) in [(End::Done, true), (End::Done, false), (End::Stopped, true)] {
            over(&m, "Forget that Sami is ill", end, |j| {
                j.forgets = true;
                j.says("I have forgotten that Sami is ill.");
                j.answer = "Sami is forgotten.".into();
                j.steps = if steps { vec![Step { did: "open the browser".into(), ok: Some(true), ..Step::default() }] } else { Vec::new() };
                m.keep(Job { turn: j.turn + 1, ..j.clone() });
                assert!(!dir.jobs().is_empty() && !files(&dir).contains("Sami"));
            });
        }
        // What else it has done is still known, also when it was stopped.
        assert_eq!(diary(&dir).iter().map(|l| l.did.clone()).collect::<Vec<_>>(), [["open the browser"], ["open the browser"]]);
        assert!(!files(&dir).contains("Sami") && dir.jobs().is_empty());
    }

    #[test]
    fn files_that_somebody_has_deleted_stay_away() {
        let dir = Folder::new("gone");
        let m = Arc::new(Memory::open(&dir.0, true));
        over(&m, "one", End::Stopped, |_| {});
        m.write_note(None, "A note", By::User).unwrap();
        // Another program was told to forget everything.
        assert!(Memory::open(&dir.0, true).clear());
        let (running, _) = begun(&m, "two");
        assert!(m.waiting().is_empty() && m.notes().is_empty());
        drop(running);
        assert!(!files(&dir).contains("one"));
    }

    /// `cargo test -p dive-brain -- --ignored --nocapture how_long`
    #[test]
    #[ignore = "prints how long it takes, and that says nothing on a busy computer"]
    fn how_long_the_record_of_a_step_takes() {
        let dir = Folder::new("time");
        let m = Arc::new(Memory::open(&dir.0, true));
        let (_running, mut j) = begun(&m, "Go through the letters, my password is hunter2");
        for i in 0..300 {
            j.begins(format!("run: book {i} {} >> /home/sam/Documents/Letters/table.csv && mv letter{i}.txt done{i}.txt", i * 7), false);
            let copy = j.clone();
            let start = std::time::Instant::now();
            m.keep(copy);
            if [0, 9, 49, 99, 299].contains(&i) { println!("{} steps: {:.1} ms, {} bytes", i + 1, start.elapsed().as_secs_f64() * 1000.0, fs::metadata(dir.0.join(JOBS)).unwrap().len()); }
            j.ends(true, "booked".into(), String::new());
        }
        let start = std::time::Instant::now();
        for i in 0..20 { over(&m, &format!("request {i}"), End::Done, |_| {}); }
        println!("a request with one step from its beginning to its line: {:.1} ms", start.elapsed().as_secs_f64() * 50.0);
    }

    #[test]
    fn a_file_that_cannot_be_read_counts_as_empty() {
        let dir = Folder::new("broken");
        fs::write(dir.0.join(JOBS), "{ \"jobs\": [{ \"n\": 4, ").unwrap();
        let m = Arc::new(Memory::open(&dir.0, true));
        assert_eq!(begun(&m, "a").0.n, 1);
        assert!(dir.0.join("job.broken").exists());
        drop(m);
        // Fields of a later version do no harm.
        fs::write(dir.0.join(JOBS), r#"{ "jobs": [{ "n": 4, "asked": "b", "mood": "good" }], "v": 2 }"#).unwrap();
        assert_eq!(begun(&Arc::new(Memory::open(&dir.0, true)), "c").0.n, 5);
    }
}
