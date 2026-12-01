//! Codex server notifications as studio [`AgentEvent`]s. Only `turn/completed` ends a
//! turn: a failed turn also sends an `error` notification first, which is kept to
//! explain the failure rather than ending the turn twice.

use std::collections::HashMap;

use serde_json::Value;

use super::items::{item_completed, item_started};
use super::models::ModelState;
use super::rate_limits::{limit_reached, usage_from_rate_limits};
use super::text_field;
use crate::agent::protocol::{AgentEvent, TokenUsage, Usage};
use crate::agent::tokens::parse_codex_breakdown;

/// `codexErrorInfo` values that mean a usage or rate limit stopped the turn.
const LIMIT_ERRORS: [&str; 3] = [
    "usageLimitExceeded",
    "rateLimitExceeded",
    "sessionBudgetExceeded",
];

/// `codexErrorInfo` when the account may not use the requested model.
const MODEL_NOT_FOUND: &str = "modelNotFound";

/// Maps notifications, remembering what later ones need: the last rate-limit snapshot
/// and error messages Codex sent ahead of a failed turn's `turn/completed`.
#[derive(Debug, Default)]
pub(super) struct NotificationMapper {
    last_usage: Option<Usage>,
    last_tokens: TokenUsage,
    turn_errors: HashMap<String, String>,
}

impl NotificationMapper {
    pub(super) fn map(
        &mut self,
        method: &str,
        params: &Value,
        models: &ModelState,
    ) -> Vec<AgentEvent> {
        match method {
            "item/started" => item_started(&params["item"]),
            "item/completed" => item_completed(&params["item"]),
            "turn/completed" => self.turn_completed(&params["turn"], models),
            "thread/tokenUsage/updated" => self.token_usage_updated(params),
            "account/rateLimits/updated" => {
                let usage = usage_from_rate_limits(&params["rateLimits"]);
                self.last_usage = Some(usage);
                vec![AgentEvent::Usage(usage)]
            }
            "error" => self.error(params),
            _ => Vec::new(),
        }
    }

    fn token_usage_updated(&mut self, params: &Value) -> Vec<AgentEvent> {
        let Some(total) = params
            .pointer("/tokenUsage/total")
            .and_then(parse_codex_breakdown)
        else {
            return Vec::new();
        };
        let delta = total.saturating_sub(self.last_tokens);
        self.last_tokens = total;
        if delta.is_empty() {
            return Vec::new();
        }
        vec![AgentEvent::Tokens(delta)]
    }

    /// A retried error needs nothing; a final one is kept for its turn's completion, or
    /// shown on its own when it belongs to no turn.
    fn error(&mut self, params: &Value) -> Vec<AgentEvent> {
        if params["willRetry"].as_bool().unwrap_or(false) {
            return Vec::new();
        }
        let message = text_field(&params["error"]["message"]);
        if message.is_empty() {
            return Vec::new();
        }
        let turn_id = text_field(&params["turnId"]);
        if turn_id.is_empty() {
            return vec![AgentEvent::Notice {
                text: format!("Codex error: {message}"),
                error: true,
            }];
        }
        self.turn_errors.insert(turn_id, message);
        Vec::new()
    }

    fn turn_completed(&mut self, turn: &Value, models: &ModelState) -> Vec<AgentEvent> {
        let early_error = self.turn_errors.remove(&text_field(&turn["id"]));
        let is_error = turn["status"] == "failed";
        let error = &turn["error"];
        let mut text = text_field(&error["message"]);
        if text.is_empty() && is_error {
            text = early_error.unwrap_or_default();
        }
        let code = error["codexErrorInfo"].as_str().unwrap_or_default();
        let mut events = Vec::new();
        if LIMIT_ERRORS.contains(&code) {
            let usage = limit_reached(self.last_usage);
            self.last_usage = Some(usage);
            events.push(AgentEvent::Usage(usage));
        }
        if code == MODEL_NOT_FOUND {
            text = model_not_found_text(&text, models);
        }
        events.push(AgentEvent::TurnDone {
            is_error,
            text,
            cost_usd: 0.0,
        });
        events
    }
}

/// Name the refused model and point at the account default.
fn model_not_found_text(codex_message: &str, models: &ModelState) -> String {
    let model = models.resolved.as_deref().unwrap_or("the configured model");
    let advice = match models.account_default.as_deref() {
        Some(default) if Some(default) != models.resolved.as_deref() => {
            format!("Switch this agent to the account default “{default}”.")
        }
        _ => "Pick another Codex model for this agent.".to_string(),
    };
    format!("Codex refused the model “{model}” for this account ({codex_message}). {advice}")
}
