//! One request to the model and its reply, streamed.
//!
//! After the first request the service keeps the conversation for a while, so only what is new is sent.
//! That saves uploading every earlier picture again on each step.

use std::time::{Duration, Instant};

use anthropic::{
    Client, Error,
    error::ErrorCode,
    types::{
        beta::{
            AnthropicBeta,
            messages::{
                BetaCacheControl, BetaComputerToolset20260801, BetaContentBlock, BetaContentBlockDelta, BetaEffortLevel, BetaFallbacksParam, BetaMessage, BetaMessageParam, BetaMessageStreamEvent, BetaOutputConfig,
                BetaTextBlockParam, BetaThinkingConfigAdaptive, BetaThinkingDisplayMode, BetaThreadContinueParams, BetaThreadCreateParams, BetaTool, BetaToolInputSchema, BetaToolUnion, MessageCreateParams,
            },
        },
        messages::Model,
    },
};
use anyhow::Result;
use dive_proto::{MarkKind, Phase};

use crate::{Brain, Event, Flow, Gate, Report, action, mark_for, parse, price::{Tokens, dollars}, prompt, scene::Scene};

/// A little less than the five minutes for which the service keeps the instructions.
const WARM: Duration = Duration::from_secs(270);

pub enum Reply { Whole(Box<BetaMessage>), Stopped, Dropped }

/// The conversation as the service holds it.
#[derive(Default)]
pub struct Thread {
    previous: Option<String>,
    /// How many messages of the history the service already has.
    sent: usize,
    /// Set when the service cannot hold this conversation.
    off: bool,
}

impl Thread {
    pub fn forget(&mut self) { self.previous = None; self.sent = 0; }
}

fn effort(name: &str) -> BetaEffortLevel {
    match name { "medium" => BetaEffortLevel::Medium, "high" => BetaEffortLevel::High, "xhigh" => BetaEffortLevel::XHigh, "max" => BetaEffortLevel::Max, _ => BetaEffortLevel::Low }
}

pub async fn check(client: &Client) -> Result<(), crate::Failure> {
    client.models().list(anthropic::types::models::ModelListParams::new().limit(1)).await.map(|_| ()).map_err(|e| anyhow::Error::from(Error::from(e)).into())
}

/// The words for the user in this piece of a reply. A thought has words in it only when they are meant for the user.
fn words(event: &BetaMessageStreamEvent) -> Option<&str> {
    let BetaMessageStreamEvent::ContentBlockDelta(piece) = event else { return None };
    match &piece.delta { BetaContentBlockDelta::Text(t) => Some(t.text.as_str()), BetaContentBlockDelta::Thinking(t) => Some(t.thinking.as_str()), _ => None }.filter(|t| !t.is_empty())
}

impl Brain {
    fn head(&self) -> (Vec<BetaTextBlockParam>, Vec<BetaToolUnion>) {
        let mut tools: Vec<BetaToolUnion> = vec![BetaComputerToolset20260801::new().into()];
        for (name, description, schema) in action::own_tools() {
            tools.push(BetaTool::new(name, BetaToolInputSchema::from_raw(schema)).description(description.to_string()).eager_input_streaming(true).into());
        }
        let system = BetaTextBlockParam::new(prompt::system(&dive_host::system::system_name(), &dive_host::system::computer_name(), &self.machine.folders())).cache_control(BetaCacheControl::ephemeral());
        (vec![system], tools)
    }

    fn params(&self, messages: Vec<BetaMessageParam>, most: i64) -> MessageCreateParams {
        let mut p = MessageCreateParams::new(Model::from(self.settings.model.as_str()), messages, most).output_config(BetaOutputConfig::new().effort(effort(&self.settings.effort)));
        if !self.settings.model.contains("haiku") {
            p = p.add_beta(AnthropicBeta::ServerSideFallback2026_07_01).fallbacks(BetaFallbacksParam::Default);
            // What these models say between two steps comes as a thought, and without this it comes empty.
            p = p.add_beta(AnthropicBeta::ThinkingDisplayUpdates2026_08_18).thinking(BetaThinkingConfigAdaptive::new().display(BetaThinkingDisplayMode::Updates));
        }
        p
    }

    fn request(&self) -> MessageCreateParams {
        let p = match &self.thread.previous {
            Some(id) => self.params(self.history[self.thread.sent..].to_vec(), 16_000).thread(BetaThreadContinueParams::new(id.clone())),
            None => {
                let (system, tools) = self.head();
                let p = self.params(self.history.clone(), 16_000).system(system).tools(tools);
                if self.thread.off { p } else { p.thread(BetaThreadCreateParams::new()) }
            }
        };
        let p = p.cache_control(BetaCacheControl::ephemeral());
        if self.thread.off { p } else { p.add_beta(AnthropicBeta::MessageThreads2026_08_12) }
    }

    /// Opens the connection and lets the service read the standing instructions, so that the next request does not wait for it.
    /// Does nothing when they are still fresh.
    pub async fn warm_up(&mut self) -> Result<(), crate::Failure> {
        if self.warm.is_some_and(|t| t.elapsed() < WARM) || self.spent >= self.settings.limit_usd { return Ok(()); }
        let (system, tools) = self.head();
        let p = self.params(vec![BetaMessageParam::user("ready")], 0).system(system).tools(tools);
        let message = self.client.beta().messages().create(p).await.map_err(|e| anyhow::Error::from(Error::from(e)))?;
        // This says nothing about the conversation that may be there already.
        let tokens = self.history_tokens;
        self.count(&message);
        self.history_tokens = tokens;
        Ok(())
    }

    fn count(&mut self, message: &BetaMessage) {
        let u = &message.usage;
        let t = Tokens { input: u.input_tokens, output: u.output_tokens, cache_read: u.cache_read_input_tokens.unwrap_or(0), cache_write: u.cache_creation_input_tokens.unwrap_or(0) };
        self.warm = Some(Instant::now());
        self.history_tokens = t.input + t.cache_read + t.cache_write + t.output;
        self.pay(dollars(&self.settings.model, t));
    }

    /// Streams one reply and shows its first target while the rest is still being written.
    pub(crate) async fn reply(&mut self, scene: &Scene, start: Instant, report: &mut Report) -> Result<Reply> {
        let mut tries = 0;
        loop {
            let threaded = self.thread.previous.is_some();
            let mut said = false;
            match self.stream(scene, start, report, &mut said).await {
                Ok(Reply::Whole(m)) => {
                    // The reply itself is part of what the service holds. The caller adds it to the history next.
                    if !self.thread.off { self.thread.previous = Some(m.id.clone()); self.thread.sent = self.history.len() + 1; }
                    return Ok(Reply::Whole(m));
                }
                Ok(other) => return Ok(other),
                Err(e) => {
                    tries += 1;
                    let code = e.downcast_ref::<Error>().and_then(|e| if let Error::Api(a) = e { a.error_code().cloned() } else { None });
                    match code {
                        Some(ErrorCode::ThreadNotFound | ErrorCode::ThreadAlreadyContinued | ErrorCode::ThreadContinueInFlight) if threaded && tries < 3 => self.thread.forget(),
                        Some(ErrorCode::ThreadUnsupportedRequest | ErrorCode::ThreadNotFound) if !self.thread.off => { self.thread.forget(); self.thread.off = true; }
                        // The line broke or the service gave up in the middle. Nothing was done yet, so the whole reply can be asked for again.
                        None if !said && tries < 3 && matches!(e.downcast_ref::<Error>(), Some(Error::Event(_) | Error::Connection(_) | Error::Timeout(_))) => self.thread.forget(),
                        _ => return Err(e),
                    }
                }
            }
        }
    }

    async fn stream(&mut self, scene: &Scene, start: Instant, report: &mut Report, said: &mut bool) -> Result<Reply> {
        self.forget_checks();
        let mut plan = self.plan();
        let (mut flow, mut gate) = (self.flow.clone(), self.gate.clone());
        let mut open = *gate.borrow_and_update() == Gate::Go;
        if open { self.tell(Event::Phase(Phase::Thinking)); }
        // On a bad day this takes seconds, with several attempts. The user must be able to stop it.
        let mut stream = {
            let mut request = std::pin::pin!(self.client.beta().messages().create_stream(self.request()).accumulate().into_future());
            loop {
                tokio::select! {
                    s = &mut request => break s.map_err(Error::from)?,
                    _ = flow.wait_for(|f| *f == Flow::Stop) => return Ok(Reply::Stopped),
                    g = gate.wait_for(|g| *g != Gate::Wait), if !open => {
                        if !g.is_ok_and(|g| *g == Gate::Go) { return Ok(Reply::Dropped); }
                        open = true;
                        self.tell(Event::Phase(Phase::Thinking));
                    }
                }
            }
        };
        let mut held: Vec<Event> = Vec::new();
        let (mut shown, mut speaking) = (false, false);
        loop {
            let event = tokio::select! {
                e = stream.try_next() => match e.map_err(Error::from)? { Some(e) => e, None => break },
                _ = flow.wait_for(|f| *f == Flow::Stop) => return Ok(Reply::Stopped),
                g = gate.wait_for(|g| *g != Gate::Wait), if !open => {
                    if !g.is_ok_and(|g| *g == Gate::Go) { return Ok(Reply::Dropped); }
                    open = true;
                    self.tell(Event::Phase(Phase::Thinking));
                    for e in held.drain(..) { self.tell(e); }
                    continue;
                }
            };
            let mut news = None;
            if let Some(t) = words(&event) {
                report.first_word.get_or_insert_with(|| start.elapsed());
                (*said, speaking) = (true, true);
                news = Some(Event::Say(t.into(), false));
            }
            // What follows can be a long step, and the last sentence must not wait for it.
            if matches!(event, BetaMessageStreamEvent::ContentBlockStop(_)) && std::mem::take(&mut speaking) { news = Some(Event::Say(String::new(), true)); }
            if let BetaMessageStreamEvent::ContentBlockStop(stop) = &event
                && !stop.incomplete.unwrap_or(false)
                && let Some(BetaContentBlock::ToolUse(call)) = stream.message_so_far().and_then(|m| m.content.get(stop.index as usize))
            {
                self.foresee(call, scene, &mut plan);
                if !shown && let Ok(action) = parse(call) && let Some(mark) = mark_for(&action, scene, MarkKind::Target) {
                    shown = true;
                    news = Some(Event::Mark(mark));
                }
            }
            if let Some(e) = news { if open { self.tell(e); } else { held.push(e); } }
        }
        let message = stream.final_message().await.map_err(Error::from)?;
        if !open {
            if !self.certain().await { self.count(&message); return Ok(Reply::Dropped); }
            self.tell(Event::Phase(Phase::Thinking));
            for e in held { self.tell(e); }
        }
        self.count(&message);
        Ok(Reply::Whole(Box::new(message)))
    }
}
