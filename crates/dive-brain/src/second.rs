//! The small second model: one question, one answer in a fixed form.

use std::{sync::{Arc, Mutex}, time::{Duration, Instant}};

use anthropic::{
    Client,
    types::{
        beta::{
            AnthropicBeta,
            messages::{
                BetaCacheControl, BetaContentBlockParam, BetaEffortLevel, BetaFallbacksParam, BetaJsonOutputFormat, BetaMessageParam, BetaOutputConfig, BetaStopReason, BetaTextBlockParam, BetaThinkingConfigDisabled,
                BetaThinkingConfigParam, MessageCreateParams,
            },
        },
        messages::Model,
    },
};
use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::price::{Tokens, dollars};

/// Which model answers, and how much it may think.
#[derive(Clone, Debug, PartialEq)]
pub struct Style { pub model: String, pub effort: String, pub think: bool }

/// Measured with `tests/judge`: more thought makes the user wait longer and finds hardly more.
impl Default for Style { fn default() -> Self { Self { model: "claude-haiku-5-5".into(), effort: "medium".into(), think: true } } }

#[derive(Clone)]
pub struct Second { client: Client, style: Style, /// What answers have cost that nobody waited for.
    late: Arc<Mutex<f64>> }

/// An answer, what it cost and how long it took.
pub struct Told<T> { pub answer: T, pub usd: f64, pub took: Duration }

impl Second {
    pub fn new(client: Client, style: Style) -> Self { Self { client, style, late: Arc::default() } }

    /// The same one, but it answers at once and does not think.
    pub fn quick(&self) -> Self { Self { style: Style { effort: "low".into(), think: false, ..self.style.clone() }, ..self.clone() } }

    /// Lets an answer come that nobody needs any more, because it costs the same. `usd` picks its price out of it.
    pub fn let_go<T: Send + 'static>(&self, answer: impl Future<Output = Result<T>> + Send + 'static, usd: impl FnOnce(T) -> f64 + Send + 'static) {
        let late = self.late.clone();
        tokio::spawn(async move { if let Ok(a) = answer.await { *late.lock().unwrap() += usd(a); } });
    }

    /// The price of those answers since the last time.
    pub fn late(&self) -> f64 { std::mem::take(&mut *self.late.lock().unwrap()) }

    /// `form` is the JSON schema of the answer, so that nothing has to be read out of sentences.
    pub async fn ask<T: DeserializeOwned>(&self, instructions: &'static str, content: Vec<BetaContentBlockParam>, form: Value) -> Result<Told<T>> {
        let start = Instant::now();
        let s = &self.style;
        let effort = match s.effort.as_str() { "medium" => BetaEffortLevel::Medium, "high" => BetaEffortLevel::High, _ => BetaEffortLevel::Low };
        let mut p = MessageCreateParams::new(Model::from(s.model.as_str()), vec![BetaMessageParam::user(content)], if s.think { 4000 } else { 400 })
            .system(vec![BetaTextBlockParam::new(instructions).cache_control(BetaCacheControl::ephemeral())])
            .output_config(BetaOutputConfig::new().effort(effort).format(BetaJsonOutputFormat::new(form)));
        if s.model.contains("haiku") {
            if !s.think { p = p.thinking(BetaThinkingConfigParam::Disabled(BetaThinkingConfigDisabled::new())); }
        } else {
            p = p.add_beta(AnthropicBeta::ServerSideFallback2026_07_01).fallbacks(BetaFallbacksParam::Default);
        }
        let message = tokio::time::timeout(Duration::from_secs(12), async { self.client.beta().messages().create(p).await }).await.context("the check took too long")??;
        let u = &message.usage;
        let usd = dollars(&s.model, Tokens { input: u.input_tokens, output: u.output_tokens, cache_read: u.cache_read_input_tokens.unwrap_or(0), cache_write: u.cache_creation_input_tokens.unwrap_or(0) });
        if message.stop_reason != Some(BetaStopReason::EndTurn) { bail!("the check gave no answer ({:?})", message.stop_reason); }
        Ok(Told { answer: serde_json::from_str(&message.text()).context("the check gave no valid answer")?, usd, took: start.elapsed() })
    }
}
