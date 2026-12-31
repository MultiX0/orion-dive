//! The loop between the model and the computer.

mod action;
mod diary;
mod disk;
mod facts;
mod fold;
pub mod guard;
mod handover;
mod hands;
mod harm;
mod job;
pub mod judge;
mod memory;
mod names;
mod notes;
mod permit;
mod places;
mod price;
mod prompt;
mod resume;
mod rules;
mod same;
mod scene;
pub mod second;
mod secrets;
mod session;
mod shell;
mod sight;
mod spoken;
pub mod steer;
mod talk;
#[cfg(test)]
mod tests;
mod track;
mod trouble;
mod verdict;

use std::{sync::{Arc, Mutex}, time::{Duration, Instant}};

use anthropic::{
    Client, ClientBuilder,
    types::beta::messages::{
        BetaBase64ImageSourceMediaType, BetaContentBlockParam, BetaImageBlockParam, BetaMessageParam, BetaStopReason, BetaTextBlockParam, BetaToolResultBlockParam,
        BetaToolResultBlockParamContentItem, BetaToolUseBlock,
    },
};
use anyhow::{Context as _, Result, bail};
use dive_host::{Control, Frame, Machine, MouseButton, Played, Power, files::Files, keys::Key, system::Figure};
use dive_proto::{Deed, Mark, MarkKind, Mode, Note, Part, Phase, Question, Trouble};
use tokio::{sync::{mpsc::{UnboundedReceiver, UnboundedSender}, oneshot, watch}, task::JoinHandle};

pub use action::{Action, FileStep};
pub use memory::{Memory, Page};
pub use permit::Answer;
pub use price::{Tokens, dollars};
pub use spoken::Veil;
pub use trouble::Failure;
use judge::Judgement;
use handover::{LIST_NOW, Noted, only_notes, spoken};
use hands::{Rein, Waiting};
use job::Job;
use permit::{Consent, plain_question, plainly, target_of, written};
use scene::{Patience, Scene, settle};
use second::{Second, Style};
use track::Track;

/// The API asks for exactly this text on the actions after a failed one.
const SKIPPED: &str = "Not executed: an earlier computer action in this turn failed.";
/// For a reply without a word at the end. What was said before the last steps has gone by, and perhaps nothing was said at all.
const SILENT: &str = "The user has heard nothing since your last step. Tell them the result now, in one short sentence.";
/// The last stop. The spending limit ends a request long before that.
const MOST_STEPS: usize = 300;
/// From here on a new request starts with the memory instead of the whole history.
const LONG_HISTORY: i64 = 60_000;
const FULL_HISTORY: i64 = 400_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub key: String,
    pub model: String,
    pub effort: String,
    /// Spending limit for this session in dollars.
    pub limit_usd: f64,
    /// Another address for the API, for tests.
    pub base_url: Option<String>,
}

#[derive(Debug)]
pub enum Event {
    Phase(Phase),
    /// A piece of the answer, and whether it is the last one.
    Say(String, bool),
    Mark(Mark),
    /// `refused` when the step was not allowed and so did not happen.
    Did { deed: Deed, name: String, detail: String, ok: bool, refused: bool },
    Figure(Figure),
    Confirm { question: Box<Question>, reply: oneshot::Sender<Answer> },
    Cost { task: f64, total: f64 },
    /// The second model has judged a step, and the step had to wait this long for it.
    Checked { step: String, judgement: Judgement, waited: Duration },
    /// This sentence on the screen, in a file or in the output of a command tries to give orders.
    Steers(String),
    /// The request has taken up what the user has said in between, by number.
    Taken(u64),
    /// The parts of a longer request, always all of them. None when it is over.
    Job(Vec<Part>),
    /// A note or a request has come or gone in the memory, or everything was `forgotten`.
    Memory { forgotten: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow { Run, Pause, Stop }

/// Lets the model start on a sentence before it is certain that the speaker has finished.
/// Until `Go` nothing is said, shown or done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate { Wait, Go, Drop }

/// What one request took, for the speed record.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub answer: String,
    pub steps: usize,
    pub actions: usize,
    pub usd: f64,
    pub first_action: Option<Duration>,
    pub first_word: Option<Duration>,
    pub total: Duration,
    pub model_time: Duration,
    /// How many steps the second model has judged, and how long they had to wait for it.
    pub checks: usize,
    pub check_time: Duration,
    /// How many conversations it went through.
    pub conversations: usize,
}

enum End { Finished, Stopped, Dropped }

struct Stopped;

pub struct Brain {
    machine: Arc<dyn Machine>,
    settings: Settings,
    client: Client,
    out: UnboundedSender<Event>,
    flow: watch::Receiver<Flow>,
    words: UnboundedReceiver<(u64, String)>,
    history: Vec<BetaMessageParam>,
    history_tokens: i64,
    spent: f64,
    /// `spent` when the request began.
    begun: f64,
    track: Track,
    /// The model holds the left button of the mouse down.
    holding: bool,
    consent: Consent,
    second: Second,
    reading: steer::Reading,
    /// What belongs into a window and not into the shell.
    sight: sight::Sight,
    /// `checks` and `check_time` of the request.
    checked: (usize, Duration),
    mode: watch::Receiver<Mode>,
    /// The file steps of this session, so that they can be undone.
    files: Arc<Mutex<Files>>,
    gate: watch::Receiver<Gate>,
    thread: talk::Thread,
    /// When the service last read the standing instructions. It keeps them for five minutes.
    warm: Option<Instant>,
    memory: Arc<Memory>,
    /// What stands in for it while it is switched off. It ends with this session.
    own: Arc<Memory>,
    /// The one of them in which the newest request is written down.
    book: Arc<Memory>,
    /// How often the memory was emptied or switched when this conversation began, and the notes that it knows.
    era: u64,
    noted: Vec<Note>,
    /// The device that this one works for.
    from: String,
    /// The record of the newest request, and what shows that it is still running.
    job: Job,
    running: Option<memory::Running>,
    /// The newest step has really begun. Its record is ahead of it.
    under_way: bool,
    /// So long a conversation may get, and how long this one was after its first reply.
    long: i64,
    opened: i64,
    /// The last steps with what came of them, and how often in a row that was the same.
    same: (u64, usize),
    /// The requests that were interrupted, and the ones among them that this conversation knows already, with whether it knows all of their words.
    waiting: Vec<Job>,
    aware: Vec<(u64, bool)>,
    /// Which of them the user wants to go on, as soon as that is known.
    meaning: Option<resume::Meaning>,
    /// The next conversation begins without anything from before.
    bare: bool,
    /// The parts that the user sees.
    shown: Vec<Part>,
    /// What the user has heard last, when it was the answer to a request that is over.
    heard: Option<String>,
    /// The record as it was when everything that had been read was fine.
    sure: Job,
    /// What the last checks of the last request have found, and the work of writing its end, with whether a line comes of it.
    closing: Option<oneshot::Receiver<steer::Late>>,
    writing: Option<(bool, JoinHandle<()>)>,
    /// What was spent after the last answer.
    owed: Arc<Mutex<f64>>,
}

fn client(settings: &Settings, retries: u32) -> Result<Client> {
    let client = ClientBuilder::new().api_key(&settings.key).max_retries(retries);
    #[cfg(target_os = "android")]
    let client = client.http_client(android()?);
    Ok(match &settings.base_url { Some(url) => client.base_url(url), None => client }.build()?)
}

/// Android checks certificates in Java only. The list of Mozilla comes with the program there.
#[cfg(target_os = "android")]
fn android() -> Result<anthropic::transport::ReqwestClient> {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider())).with_safe_default_protocol_versions()?.with_root_certificates(roots).with_no_client_auth();
    Ok(anthropic::transport::ReqwestClient::configure(|b| b.tls_backend_preconfigured(config))?)
}

/// Asks whether a key is good. Costs nothing.
pub async fn check(key: &str, base_url: Option<&str>) -> Result<(), Failure> {
    let settings = Settings { key: key.into(), model: String::new(), effort: String::new(), limit_usd: 0.0, base_url: base_url.map(Into::into) };
    talk::check(&client(&settings, 3)?).await
}

/// The date and the time where the computer is, for words like "today".
fn now() -> String { jiff::ZonedDateTime::now().strftime("%A, %-d %B %Y, %H:%M").to_string() }

impl Brain {
    /// `words` brings what the user says while a request is being carried out, each with a number.
    pub fn new(machine: Arc<dyn Machine>, settings: Settings, mode: watch::Receiver<Mode>, out: UnboundedSender<Event>, flow: watch::Receiver<Flow>, words: UnboundedReceiver<(u64, String)>) -> Result<Self> {
        Ok(Self { machine, client: client(&settings, 3)?, second: Second::new(client(&settings, 1)?, Style::default()), reading: Default::default(), sight: Default::default(), checked: Default::default(), settings, mode, out, flow, words, history: Vec::new(), history_tokens: 0, spent: 0.0, begun: 0.0,
            track: Track::default(), holding: false, consent: Consent::new(), files: Arc::default(), gate: watch::channel(Gate::Go).1, thread: talk::Thread::default(), warm: None,
            memory: Arc::default(), own: Arc::default(), book: Arc::default(), era: 0, noted: Vec::new(), from: String::new(), job: Job::default(), running: None, under_way: false, long: handover::long(), opened: 0, same: Default::default(), waiting: Vec::new(), aware: Vec::new(), meaning: None, bare: false, shown: Vec::new(), heard: None, sure: Job::default(), closing: None, writing: None, owed: Arc::default() })
    }

    /// Works with this memory, for the device with this name. Without it everything is forgotten when the program ends.
    pub fn remembering(mut self, memory: Arc<Memory>, from: &str) -> Self {
        (self.era, self.memory, self.from) = (memory.era(), memory, from.into());
        self.look_over_past();
        self
    }

    /// Takes over another key, model or limit. The conversation goes on from the memory, because one model does not read the thoughts of another.
    pub fn change(&mut self, settings: Settings) -> Result<()> {
        if settings == self.settings { return Ok(()); }
        let same = Settings { limit_usd: self.settings.limit_usd, ..settings.clone() } == self.settings;
        if !same {
            self.client = client(&settings, 3)?;
            self.second = Second::new(client(&settings, 1)?, Style::default());
            self.start_afresh();
            self.warm = None;
        }
        self.settings = settings;
        Ok(())
    }

    pub fn spent(&self) -> f64 { self.spent }

    fn tell(&self, e: Event) { let _ = self.out.send(e); }

    fn pay(&mut self, usd: f64) {
        self.spent += usd + self.second.late();
        self.tell(Event::Cost { task: self.spent - self.begun, total: self.spent });
    }

    async fn on_machine<T: Send + 'static>(&self, f: impl FnOnce(&dyn Machine) -> Result<T> + Send + 'static) -> Result<T> {
        let m = self.machine.clone();
        tokio::task::spawn_blocking(move || f(m.as_ref())).await?
    }

    /// Work that goes on while the result `Waiting` is there and the user does not stop it.
    fn rein(&self) -> (Rein, Waiting) { Rein::new(&self.flow) }

    /// Returns when work may go on, and whether there was a pause since the last time, or `Stopped`.
    async fn may_go_on(&mut self) -> Result<bool, Stopped> {
        // It can be over again, for example when it came while the model was writing.
        let (missed, mut paused) = (self.flow.has_changed().unwrap_or(false), false);
        loop {
            let flow = *self.flow.borrow_and_update();
            match flow {
                Flow::Stop => return Err(Stopped),
                Flow::Run => { if paused { self.tell(Event::Phase(Phase::Acting)); } return Ok(paused || missed); }
                Flow::Pause => if !paused { paused = true; self.tell(Event::Phase(Phase::Paused)); }
            }
            if self.flow.changed().await.is_err() { return Err(Stopped); }
        }
    }

    /// Carries out one request from start to end.
    pub async fn ask(&mut self, text: &str) -> Result<Report, Failure> { self.ask_early(text, watch::channel(Gate::Go).1).await.map(Option::unwrap_or_default) }

    /// Like `ask`, but holds everything back until the gate opens. `None` when the request was withdrawn.
    pub async fn ask_early(&mut self, text: &str, gate: watch::Receiver<Gate>) -> Result<Option<Report>, Failure> {
        let start = Instant::now();
        let mut report = Report { conversations: 1, ..Report::default() };
        self.look_back().await;
        self.settle_up();
        self.begun = self.spent;
        self.checked = Default::default();
        self.gate = gate;
        while self.words.try_recv().is_ok() {}
        self.choose_book();
        if self.history_tokens > LONG_HISTORY.min(self.long) { self.start_afresh(); }
        let (kept, aware, noted) = (self.history.len(), self.aware.len(), self.noted.clone());
        self.consent.begin(text);
        self.track.next_request();
        self.reading.begin();
        self.sight.begin();
        self.begin_record(text);
        let mut result = trouble::guarded(self.work(text, start, &mut report)).await;
        self.forget_checks();
        if std::mem::take(&mut self.holding) { let _ = self.on_machine(|m| m.button(MouseButton::Left, false)).await; }
        // Nobody wants to hear why something failed that was not meant.
        if result.is_err() && !self.certain().await { result = Ok(End::Dropped); }
        // After an answer the checks go on. The record waits for them, and with it the next request.
        if !matches!(result, Ok(End::Finished)) { self.reading.stop(); }
        report.total = start.elapsed();
        report.usd = self.spent - self.begun;
        (report.checks, report.check_time) = self.checked;
        let result = result.map_err(Failure::from);
        match &result {
            Ok(End::Dropped) => { self.history.truncate(kept); self.aware.truncate(aware); self.noted = noted; self.consent.withdraw(); self.thread.forget(); self.withdraw_record(); return Ok(None); }
            Ok(End::Finished) => self.bare = false,
            Ok(End::Stopped) => { report.answer = "Stopped.".into(); self.consent.break_off(true); self.start_afresh(); }
            // Something that it remembers can be the reason for a no. The next conversation begins without that, or there would be no way out.
            Err(f) => { self.consent.break_off(false); self.start_afresh(); self.bare = f.what == Trouble::Declined; }
        }
        if self.is_doubtful() { self.leave_behind(); }
        if self.job.forgets { self.start_afresh(); self.consent.forget(); }
        self.tell(Event::Say(String::new(), true));
        self.tell(Event::Phase(if result.is_ok() { Phase::Done } else { Phase::Failed }));
        // Whoever was away for too long takes everything with him that could tell this program to stop.
        let end = match &result { Ok(End::Stopped) if self.flow.has_changed().is_err() => job::End::Gone, Ok(End::Stopped) => job::End::Stopped, Ok(_) => job::End::Done, Err(f) => f.into() };
        self.end_record(end, if end == job::End::Done { &report.answer } else { "" });
        result.map(|_| Some(report))
    }

    /// Starts the next request without the earlier pictures. It begins with what the memory says about them. The history itself is never edited.
    fn start_afresh(&mut self) {
        self.history.clear();
        self.aware.clear();
        self.noted.clear();
        (self.history_tokens, self.opened) = (0, 0);
        self.thread.forget();
    }

    /// Waits until the request is certain. `false` when it was withdrawn.
    async fn certain(&mut self) -> bool { self.gate.wait_for(|g| *g != Gate::Wait).await.is_ok_and(|g| *g == Gate::Go) }

    async fn work(&mut self, text: &str, start: Instant, report: &mut Report) -> Result<End> {
        // The start of a request comes the same way as the end of a pause.
        self.flow.mark_unchanged();
        let past = self.remembered();
        let (scene, past) = tokio::join!(self.on_machine(Scene::look), past);
        let mut scene = scene?;
        let jpeg = scene.jpeg()?;
        self.look_over(&scene.describe(), vec![jpeg.clone()]);
        // What the model gets to read next.
        let mut turn = self.opening(&scene, jpeg, past, text);
        let (mut again, mut silent) = (0, false);
        // The model was asked for its list, so a new conversation comes next.
        let mut leaving = false;
        // The words beside notes that were a whole reply. When nothing comes after them, they were the answer.
        let mut beside = String::new();
        // An answer that stands, while something about it is still said.
        let mut stands = String::new();
        for step in 1..=MOST_STEPS {
            match self.may_go_on().await {
                Err(_) => return Ok(End::Stopped),
                Ok(false) => {}
                Ok(true) => {
                    self.track.touched();
                    scene = self.on_machine(Scene::look).await?;
                    let (seen, jpeg) = (scene.describe(), scene.jpeg()?);
                    self.look_over(&seen, vec![jpeg.clone()]);
                    turn.push(BetaTextBlockParam::new(format!("Somebody has worked on this computer in between. It looks like this now.\n\n{seen}")).into());
                    turn.push(BetaImageBlockParam::from_bytes(jpeg, BetaBase64ImageSourceMediaType::Jpeg).into());
                }
            }
            if !turn.is_empty() { self.history.push(BetaMessageParam::user(std::mem::take(&mut turn))); }
            if self.spent >= self.settings.limit_usd { bail!(Failure::new(Trouble::Limit, format!("{:.2}", self.settings.limit_usd))); }
            if self.history_tokens > FULL_HISTORY { bail!(Failure::new(Trouble::TooLong, "")); }
            report.steps = step;
            self.track.look(scene.front(), &scene.controls);
            let asked = Instant::now();
            let message = match self.reply(&scene, start, report).await? { talk::Reply::Whole(m) => *m, talk::Reply::Stopped => return Ok(End::Stopped), talk::Reply::Dropped => return Ok(End::Dropped) };
            report.model_time += asked.elapsed();
            if self.opened == 0 { self.opened = self.history_tokens; }
            let words = spoken(&message);
            self.job.answered = true;
            self.job.says(&words);
            match &message.stop_reason {
                Some(BetaStopReason::ToolUse) => {}
                Some(BetaStopReason::EndTurn) => {
                    report.answer = message.text();
                    if report.answer.trim().is_empty() { report.answer = std::mem::take(&mut beside); }
                    if !stands.is_empty() { report.answer = format!("{}\n\n{}", std::mem::take(&mut stands), report.answer).trim().into(); }
                    // A reply with nothing in it is not allowed in a history.
                    if message.content.is_empty() { self.thread.forget(); } else { self.history.push(message.into()); }
                    // It was asked for its list and not for an end.
                    let early = std::mem::take(&mut leaving) && (report.answer.trim().is_empty() || self.job.unfinished());
                    if early { turn = self.hand_over(&scene).await?; report.conversations += 1; }
                    let over = turn.is_empty() && !report.answer.trim().is_empty();
                    if !self.listen(&mut turn, over).await && over && !turn.is_empty() { stands.clone_from(&report.answer); }
                    if turn.is_empty() {
                        if silent || !report.answer.trim().is_empty() { return Ok(End::Finished); }
                        silent = true;
                        turn.push(BetaTextBlockParam::new(SILENT).into());
                    }
                    continue;
                }
                Some(BetaStopReason::Refusal) => bail!(Failure::new(Trouble::Declined, "")),
                // Nothing of this reply may run. Asking again usually works.
                Some(BetaStopReason::SchemaEnforcementFailed) if again < 2 => { again += 1; self.thread.forget(); continue; }
                Some(BetaStopReason::MaxTokens) => bail!(Failure::new(Trouble::TooLong, "")),
                other => bail!("the model stopped early ({other:?})"),
            }
            let calls: Vec<BetaToolUseBlock> = message.tool_uses().cloned().collect();
            self.history.push(message.into());
            self.tell(Event::Phase(Phase::Acting));
            (turn, scene) = match self.act(&calls, scene, start, report).await? { Some(r) => r, None => return Ok(End::Stopped) };
            beside = if calls.iter().all(only_notes) && !self.job.unfinished() { words } else { String::new() };
            if std::mem::take(&mut leaving) { turn = self.hand_over(&scene).await?; beside.clear(); report.conversations += 1; }
            // Somebody who has just said something does not wait for that.
            if !self.listen(&mut turn, false).await && self.full() { leaving = true; turn.push(BetaTextBlockParam::new(LIST_NOW).into()); }
        }
        bail!(Failure::new(Trouble::TooLong, format!("{MOST_STEPS}")))
    }

    /// Adds what the user has said since the last step, and a warning when something that was read tries to give orders. `true` when the user has said
    /// something. `over` when the answer has been given already.
    async fn listen(&mut self, blocks: &mut Vec<BetaContentBlockParam>, over: bool) -> bool {
        self.take_in().await;
        let mut heard = false;
        while let Ok((n, text)) = self.words.try_recv() {
            heard = true;
            self.tell(Event::Taken(n));
            self.consent.said.push(text.clone());
            self.job.adds(&text);
            blocks.push(BetaTextBlockParam::new(format!("The user says now: {text}")).into());
        }
        if heard { self.jot(); }
        if let Some(t) = self.whole_words() { blocks.push(BetaTextBlockParam::new(t).into()); }
        if self.consent.tricked.is_some() && !self.reading.told { self.reading.told = true; blocks.push(BetaTextBlockParam::new(if over && !heard { steer::LATE } else { steer::NOTE }).into()); }
        heard
    }

    /// Runs the calls of one reply in order. The first failure stops the rest.
    async fn act(&mut self, calls: &[BetaToolUseBlock], mut scene: Scene, start: Instant, report: &mut Report) -> Result<Option<(Vec<BetaContentBlockParam>, Scene)>> {
        // Notes come first and beside everything else: they need no time, and a step that fails does not touch them.
        let (notes, calls): (Vec<&BetaToolUseBlock>, Vec<&BetaToolUseBlock>) = calls.iter().partition(|c| only_notes(c));
        let mut notes: Vec<_> = notes.into_iter().map(|c| (c, self.write_down(c))).collect();
        self.show_parts();
        // What the model had read before this reply is mostly looked over by now.
        self.take_in().await;
        // What changes the memory comes after the steps. Only behind this one there is nothing more.
        if calls.iter().any(|c| c.name == "power") { for (_, n) in &mut notes { let said = self.noted(std::mem::replace(n, Noted::Said(Ok(String::new())))).await; *n = Noted::Said(said); } }
        let mut blocks: Vec<BetaContentBlockParam> = Vec::new();
        let (mut failed, mut changed, mut opened, mut paused) = (false, false, false, false);
        // Its numbers and places are for the next reply, this one was written before.
        let mut newest = None;
        let (mut read, mut pictures) = (String::new(), Vec::new());
        let origin = scene.frame.clone();
        for (i, &call) in calls.iter().enumerate() {
            match self.may_go_on().await { Ok(p) => paused |= p, Err(_) => return Ok(None) }
            if failed { blocks.push(call.error_result(SKIPPED).into()); continue; }
            let action = match parse(call) {
                Ok(a) => a,
                Err(e) => { failed = true; blocks.push(call.error_result(e.to_string()).into()); continue; }
            };
            report.first_action.get_or_insert_with(|| start.elapsed());
            report.actions += 1;
            if let Some(mark) = mark_for(&action, &scene, kind_of(&action)) { self.tell(Event::Mark(mark)); }
            let (deed, mut name) = deed_of(&action, &scene);
            let secret = match &action { Action::Type { .. } => self.track.secret(), Action::Fill { .. } => target_of(&action, &scene).is_some_and(|c| c.password || c.role == "password text"), _ => false };
            if secret && let Action::Type { text } | Action::Fill { text, .. } = &action { name = format!("{} characters", text.chars().count()); }
            let had = self.job.steps.len();
            self.under_way = false;
            let mut flow = self.flow.clone();
            let done = tokio::select! {
                biased;
                _ = flow.wait_for(|f| *f == Flow::Stop) => None,
                d = self.one(call, &action, &scene, changed, paused) => Some(d),
            };
            let Some(done) = done else {
                if !self.under_way && self.job.steps.len() > had { self.job.takes_back(); }
                // Half of a text can stand there now.
                self.track.unsure();
                return Ok(None);
            };
            let recorded = self.job.steps.len() > had;
            changed |= action.changes_screen() && done.is_ok();
            if action.changes_screen() && !matches!(action, Action::Screenshot | Action::Wait { .. } | Action::Move { .. }) { self.sight.seen(); }
            opened |= matches!(action, Action::Open { .. });
            // What a step has found as it was is as it was for the next one.
            paused &= done.is_err() || !same::lands(&action);
            match done {
                Ok(result) => {
                    self.tell(Event::Did { deed, name, detail: result.short(), ok: true, refused: false });
                    if recorded { let (back, seen) = result.kept(&action); self.job.ends(true, back, seen); self.jot(); }
                    match &result { Output::Text(t) => { read.push_str(t); read.push('\n'); } Output::Picture(jpeg) | Output::Seen(jpeg, _) => pictures.push(jpeg.clone()) }
                    blocks.push(result.block(call).into());
                    if let Output::Seen(_, s) = result { newest = Some(*s); }
                }
                Err(e) => {
                    failed = true;
                    // What did not even begin matters as well, for example a no of the user.
                    if !recorded && let Some(did) = job::deed(&action, &Self::place(&action, &scene, target_of(&action, &scene), &self.track)) { self.job.begins(did, false); }
                    if self.job.steps.len() > had { self.job.ends(false, job::cut(&e.to_string(), 300), String::new()); self.jot(); }
                    self.tell(Event::Did { deed, name, detail: e.to_string(), ok: false, refused: e.is::<permit::Refused>() });
                    // Our own sentence is nothing that somebody else has written.
                    if e.to_string() != dive_host::ADMIN { read.push_str(&format!("{e}\n")); }
                    blocks.push(call.error_result(e.to_string()).into());
                }
            }
            if action.changes_screen() && i + 1 < calls.len() {
                let before = scene.frame.clone();
                self.on_machine(move |m| settle(m, &before, Patience::STEP)).await?;
            }
        }
        if changed || failed || paused {
            self.tell(Event::Phase(Phase::Looking));
            let already = matches!(calls.last().map(|c| parse(c)), Some(Ok(Action::Screenshot)));
            if !opened && !already { let o = origin.clone(); self.on_machine(move |m| settle(m, &o, Patience::TURN)).await?; }
            scene = self.on_machine(Scene::look).await?;
            let seen = scene.describe();
            read.push_str(&seen);
            blocks.push(BetaTextBlockParam::new(seen).into());
            // The same picture twice is a waste of time and money.
            if !already && scene.frame.difference(&origin) > 40 {
                let jpeg = scene.jpeg()?;
                pictures.push(jpeg.clone());
                blocks.push(BetaImageBlockParam::from_bytes(jpeg, BetaBase64ImageSourceMediaType::Jpeg).into());
            } else if !already {
                blocks.push(BetaTextBlockParam::new("The screen looks the same as in the last picture.").into());
            }
        } else if let Some(s) = newest {
            let seen = s.describe();
            if seen != scene.describe() { read.push_str(&seen); blocks.push(BetaTextBlockParam::new(seen).into()); }
            scene = s;
        }
        for (i, (call, said)) in notes.into_iter().enumerate() {
            // Nothing in there needs to be looked over, that was done when it was written.
            let said = self.noted(said).await;
            // Results stand before everything else.
            blocks.insert(i, match said { Ok(t) => call.result(t), Err(e) => call.error_result(e.to_string()) }.into());
        }
        if !calls.is_empty() { blocks.extend(self.once_more(handover::mark(&calls, &read, &pictures))); }
        self.look_over(&read, pictures);
        Ok(Some((blocks, scene)))
    }

    /// Lets one step through and does it. `own` when earlier steps of the same reply have changed the screen, `paused` when the user has been at the
    /// computer since then.
    async fn one(&mut self, call: &BetaToolUseBlock, action: &Action, scene: &Scene, own: bool, paused: bool) -> Result<Output> {
        if let Action::Press { n } | Action::Fill { n, .. } = action && !scene.lists(*n) { bail!("there is no control {n} in the newest list"); }
        if let Action::Run { command } = action && let Some(why) = self.sight.instead(command, &self.consent.said, cfg!(windows)) { bail!("{why}"); }
        // Whether the words of an older request count decides about this step, and what is written down with it.
        self.know_meaning().await?;
        let before = self.track.clone();
        if paused { self.track.touched(); }
        // What is checked must be what the step will meet, not what the model has seen some seconds ago.
        let now = self.newer(action, scene, paused).await?;
        if let Some(n) = &now { self.track.look(n.front(), &n.controls); }
        let at = now.as_ref().unwrap_or(scene);
        if same::lands(action) {
            if let Some(why) = at.closed { bail!("{why}"); }
            // What it is for must be there as it was, and after steps of our own nobody can say that.
            if paused && (own || !same::outlasts(action, (scene, &before), (at, &self.track))) { bail!(same::CHANGED); }
        }
        let action = &match &now { Some(n) => same::meant(action, scene, n, own).context(same::CHANGED)?, None => action.clone() };
        let target = target_of(action, at).cloned();
        let hidden = target.as_ref().is_some_and(|c| c.password || c.role == "password text");
        if let Action::Fill { text, .. } = action && hidden { self.memory.hides(text); }
        if let Action::Type { text } = action && self.track.secret() { self.memory.hides(text); }
        let begun = Instant::now();
        (self.consent.asked, self.consent.shown) = (false, None);
        self.permit(call, action, at, target.as_ref(), now.is_some()).await?;
        let (asked, shown) = (std::mem::take(&mut self.consent.asked), self.consent.shown.take());
        // On the disk before it happens, together with the result of the step before. So nothing can happen that a crash would hide.
        if let Some(did) = job::deed(action, &Self::place(action, at, target.as_ref(), &self.track)) { self.job.begins(did, self.consent.looks && matches!(action, Action::Run { .. })); let _ = tokio::time::timeout(Duration::from_secs(3), self.jot()).await; }
        let Ok(paused) = self.may_go_on().await else { bail!("stopped") };
        // Checking and asking takes time as well.
        if (asked || paused || begun.elapsed() > same::SOON) && let Some(later) = self.newer(action, at, asked || paused).await? {
            let mut track = self.track.clone();
            if paused { track.touched(); }
            track.look(later.front(), &later.controls);
            let (old, new) = ((at, &self.track), (&later, &track));
            let holds = if paused { same::outlasts(action, old, new) } else { same::same(action, old, new, asked) };
            if !holds || shown.is_some_and(|s| s != written(&later, &track)) { bail!(same::CHANGED); }
            self.track = track;
        }
        self.track.follow(action, target.as_ref(), at.front().is_some_and(|w| names::is_terminal(&w.app)));
        self.under_way = true;
        let done = self.carry_out(action, target, scene).await;
        if done.is_err() { self.track.unsure(); }
        done
    }

    async fn carry_out(&mut self, action: &Action, target: Option<Control>, scene: &Scene) -> Result<Output> {
        // Nothing of a request to a computer that is only played may reach the real one.
        if let Some(said) = played(action, self.machine.as_ref()) { return said.map(Output::text); }
        match action {
            Action::Press { .. } | Action::Fill { .. } => {
                let control = target.context("the control is gone")?;
                if control.is("disabled") { bail!("\"{}\" is switched off right now", control.name); }
                let (x, y) = control.rect.center();
                let (action, (rein, _waiting)) = (action.clone(), self.rein());
                self.on_machine(move |m| {
                    rein.check()?;
                    hands::glide(m, x, y)?;
                    rein.check()?;
                    hands::click(m, MouseButton::Left, 1)?;
                    if let Action::Fill { text, enter, .. } = action {
                        std::thread::sleep(Duration::from_millis(40));
                        rein.check()?;
                        m.chord(&[Key::Ctrl, Key::Char('a')])?;
                        if text.is_empty() { m.chord(&[Key::Delete])?; } else { hands::type_out(m, &text, &rein)?; }
                        if enter { rein.check()?; m.chord(&[Key::Enter])?; }
                    }
                    Ok(())
                }).await?;
                Ok(Output::text("done"))
            }
            Action::Facts { topics } => {
                let topics = topics.clone();
                let (facts, figures) = self.on_machine(move |_| Ok(dive_host::system::read(&topics))).await?;
                for f in figures { self.tell(Event::Figure(f)); }
                Ok(Output::text(facts.to_string()))
            }
            Action::Open { target } => {
                let target = target.clone();
                self.on_machine(move |m| {
                    let (before, frame) = (m.windows()?, m.capture()?);
                    let said = m.open(&target)?;
                    let start = Instant::now();
                    while start.elapsed() < Duration::from_secs(8) {
                        let now = m.windows()?;
                        let (old, new) = (before.iter().find(|w| w.front), now.iter().find(|w| w.front));
                        if new.is_some() && (new.map(|w| w.id) != old.map(|w| w.id) || new.map(|w| &w.title) != old.map(|w| &w.title)) {
                            settle(m, &frame, Patience { first: Duration::from_millis(1200), ..Patience::TURN })?;
                            return Ok(Output::text(said));
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    Ok(Output::text(format!("{said}, but no new window has appeared yet")))
                }).await
            }
            Action::FocusWindow { id } => { let id = *id; self.on_machine(move |m| m.focus(id)).await?; Ok(Output::text("done")) }
            Action::CloseWindow { id } => { let id = *id; self.on_machine(move |m| m.close(id)).await?; Ok(Output::text("done")) }
            Action::Run { command } => hands::run(command).await.map(Output::text),
            Action::Files(step) => {
                let (step, files, (rein, _waiting)) = (step.clone(), self.files.clone(), self.rein());
                let said = tokio::task::spawn_blocking(move || {
                    let mut files = files.lock().unwrap_or_else(|e| e.into_inner());
                    let stop = || rein.over();
                    match &step {
                        FileStep::Move { from, to } => files.relocate(from, to, false, &stop),
                        FileStep::Copy { from, to } => files.relocate(from, to, true, &stop),
                        FileStep::Trash { from } => files.trash(from, &stop),
                        FileStep::NewFolder { to } => files.new_folder(to),
                        FileStep::Undo => files.undo(),
                    }
                }).await??;
                Ok(Output::text(said))
            }
            Action::Power(p) => { let p = *p; self.on_machine(move |m| m.power(p)).await?; Ok(Output::text("done")) }
            Action::Sound { percent, muted } => {
                let (percent, muted) = (*percent, *muted);
                let (before, now) = self.on_machine(move |m| Ok(if percent.is_none() && muted.is_none() { (None, m.sound()?) } else { (m.sound().ok(), m.set_sound(percent, muted)?) })).await?;
                self.tell(Event::Figure(Figure { label: "sound".into(), number: now.percent as f64, unit: "%".into(), part: Some(now.percent as f32 / 100.0) }));
                let says = |s: &dive_host::Sound| format!("{} percent{}", s.percent, if s.muted { ", muted" } else { "" });
                // Somebody can want the old one back tomorrow.
                Ok(Output::text(says(&now) + &before.filter(|b| says(b) != says(&now)).map(|b| format!(", before that {}", says(&b))).unwrap_or_default()))
            }
            Action::Media(what) => { let what = *what; self.on_machine(move |m| m.media(what)).await?; Ok(Output::text("done")) }
            Action::Ask { question } => {
                let question = plainly(question);
                if question.chars().count() > 400 { bail!("nobody can take that in at a glance, ask it in one or two short sentences"); }
                let Answer { yes, words, .. } = self.confirm(plain_question(&question)).await;
                if words { return Ok(Output::text("The user has answered in other words, which come next.")); }
                self.consent.said.push(if yes { format!("{}{question})", permit::YES) } else { format!("No (to the question: {question})") });
                Ok(Output::text(if yes { "The user said yes." } else { "The user said no." }))
            }
            Action::Screenshot => {
                let seen = self.on_machine(Scene::look).await?;
                Ok(Output::Seen(seen.jpeg()?, Box::new(seen)))
            }
            Action::Job(_) | Action::Memory(_) => Ok(Output::text("done")),
            Action::Zoom { area } => {
                let (x0, y0) = scene.real((area.x, area.y));
                let (x1, y1) = scene.real((area.x + area.w, area.y + area.h));
                let rect = dive_host::Rect { x: x0, y: y0, w: (x1 - x0).max(1), h: (y1 - y0).max(1) };
                let frame: Frame = self.on_machine(|m| m.capture()).await?.crop(rect);
                Ok(Output::Picture(frame.fit(1280, 800, true)?.jpeg(85)?))
            }
            Action::Pointer => {
                let (x, y) = self.on_machine(|m| m.pointer()).await?;
                let k = scene.picture.0 as f64 / scene.frame.w as f64;
                Ok(Output::text(format!("X={},Y={}", (x as f64 * k) as i32, (y as f64 * k) as i32)))
            }
            Action::Wait { seconds } => { tokio::time::sleep(Duration::from_secs_f64(*seconds)).await; Ok(Output::text("done")) }
            Action::Click { .. } | Action::Drag { .. } | Action::Move { .. } | Action::Hold { .. } | Action::Scroll { .. } | Action::Type { .. } | Action::Key { .. } | Action::HoldKey { .. } => {
                let to_real = |p: Option<(i32, i32)>| p.map(|p| scene.real(p));
                let (action, place) = (action.clone(), to_real(action.place()));
                let end = if let Action::Drag { to, .. } = &action { to_real(Some(*to)) } else { None };
                let (rein, _waiting) = self.rein();
                let hold = if let Action::Hold { down } = &action { Some(*down) } else { None };
                self.holding |= hold == Some(true);
                self.on_machine(move |m| hands::act(m, &action, place, end, &rein)).await?;
                if hold == Some(false) { self.holding = false; }
                Ok(Output::text("done"))
            }
        }
    }
}

fn played(action: &Action, machine: &dyn Machine) -> Option<Result<String>> {
    let files = |what, from, to| machine.played(Played::Files { what, from, to });
    match action {
        Action::Run { command } => machine.played(Played::Command(command)),
        Action::Facts { topics } => machine.played(Played::Facts(topics)),
        Action::Files(FileStep::Move { from, to }) => files("move", from, to),
        Action::Files(FileStep::Copy { from, to }) => files("copy", from, to),
        Action::Files(FileStep::Trash { from }) => files("trash", from, ""),
        Action::Files(FileStep::NewFolder { to }) => files("new_folder", &[], to),
        Action::Files(FileStep::Undo) => files("undo", &[], ""),
        _ => None,
    }
}

enum Output {
    Text(String),
    Picture(Vec<u8>),
    /// The whole screen as it is now.
    Seen(Vec<u8>, Box<Scene>),
}

impl Output {
    fn text(s: impl Into<String>) -> Self { Output::Text(s.into()) }

    fn short(&self) -> String {
        match self { Output::Text(t) if t != "done" => t.chars().take(300).collect(), _ => String::new() }
    }

    fn block(&self, call: &BetaToolUseBlock) -> BetaToolResultBlockParam {
        match self {
            Output::Text(t) => call.result(t.clone()),
            Output::Picture(jpeg) | Output::Seen(jpeg, _) => call.result(vec![BetaToolResultBlockParamContentItem::from(BetaImageBlockParam::from_bytes(jpeg.clone(), BetaBase64ImageSourceMediaType::Jpeg))]),
        }
    }
}

fn parse(call: &BetaToolUseBlock) -> Result<Action> {
    let input = serde_json::to_value(&call.input)?;
    Action::parse(&call.name, call.toolset_name.is_some(), &input)
}

fn kind_of(action: &Action) -> MarkKind {
    match action {
        Action::Type { .. } | Action::Fill { .. } | Action::Key { .. } => MarkKind::Type,
        Action::Scroll { .. } => MarkKind::Scroll,
        Action::Move { .. } => MarkKind::Move,
        _ => MarkKind::Press,
    }
}

/// A mark in parts of the screen, around the control when there is one.
fn mark_for(action: &Action, scene: &Scene, kind: MarkKind) -> Option<Mark> {
    let (w, h) = (scene.frame.w as f32, scene.frame.h as f32);
    let control = match action {
        Action::Press { n } | Action::Fill { n, .. } => scene.control(*n),
        a => scene.control_at(scene.real(a.place()?)),
    };
    let text = control.map(|c| c.name.clone()).unwrap_or_default();
    Some(match control.filter(|c| c.rect.area() < (w * h / 6.0) as i64) {
        Some(c) => Mark { kind, x: c.rect.x as f32 / w, y: c.rect.y as f32 / h, w: c.rect.w as f32 / w, h: c.rect.h as f32 / h, text },
        None => { let (x, y) = action.place().map(|p| scene.real(p))?; Mark { kind, x: x as f32 / w, y: y as f32 / h, w: 0.0, h: 0.0, text } }
    })
}

/// What an action is and which thing it touches. The words around it belong to the controller.
fn deed_of(action: &Action, scene: &Scene) -> (Deed, String) {
    let control = || target_of(action, scene).map(|c| if c.name.is_empty() { c.role.clone() } else { c.name.clone() }).unwrap_or_default();
    let window = |id: u64| scene.windows.iter().find(|w| w.id == id).map(|w| w.title.clone()).unwrap_or_default();
    let short = |s: &str| s.chars().take(80).collect::<String>();
    let names = |paths: &[String]| short(&paths.iter().map(|p| p.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(p)).collect::<Vec<_>>().join(", "));
    match action {
        Action::Facts { topics } => (Deed::Read, topics.join(", ")),
        Action::Open { target } => (Deed::Open, target.clone()),
        Action::FocusWindow { id } => (Deed::Focus, window(*id)),
        Action::CloseWindow { id } => (Deed::Close, window(*id)),
        Action::Press { .. } => (Deed::Press, control()),
        Action::Fill { text, .. } => (Deed::Fill, short(text)),
        Action::Run { command } => (Deed::Run, command.clone()),
        Action::Files(FileStep::Move { from, .. }) => (Deed::MoveFiles, names(from)),
        Action::Files(FileStep::Copy { from, .. }) => (Deed::CopyFiles, names(from)),
        Action::Files(FileStep::Trash { from }) => (Deed::Trash, names(from)),
        Action::Files(FileStep::NewFolder { to }) => (Deed::NewFolder, names(std::slice::from_ref(to))),
        Action::Files(FileStep::Undo) => (Deed::UndoFiles, String::new()),
        Action::Power(p) => (Deed::Power, match p { Power::Shutdown => "shutdown", Power::Restart => "restart", Power::Sleep => "sleep", Power::Lock => "lock" }.into()),
        Action::Sound { percent, .. } => (Deed::Sound, percent.map(|p| p.to_string()).unwrap_or_default()),
        Action::Media(_) => (Deed::Media, String::new()),
        Action::Ask { question } => (Deed::Ask, question.clone()),
        Action::Screenshot | Action::Zoom { .. } | Action::Pointer | Action::Job(_) | Action::Memory(_) => (Deed::Look, String::new()),
        Action::Click { .. } => (Deed::Click, action.place().and_then(|p| scene.control_at(scene.real(p))).map(|c| c.name.clone()).unwrap_or_default()),
        Action::Drag { .. } => (Deed::Drag, String::new()),
        Action::Hold { down: true } => (Deed::Click, scene.control_at(scene.pointer).map(|c| c.name.clone()).unwrap_or_default()),
        Action::Move { .. } | Action::Hold { .. } => (Deed::Move, String::new()),
        Action::Scroll { .. } => (Deed::Scroll, String::new()),
        Action::Type { text } => (Deed::Type, short(text)),
        Action::Key { .. } | Action::HoldKey { .. } => (Deed::Key, String::new()),
        Action::Wait { .. } => (Deed::Wait, String::new()),
    }
}

/// What the model would be told about the screen right now.
pub fn describe_screen(machine: &dyn Machine) -> Result<String> { Ok(Scene::look(machine)?.describe()) }
