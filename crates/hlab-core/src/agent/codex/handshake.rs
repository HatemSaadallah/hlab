//! The handshake: `initialize` → `initialized` → `skills/extraRoots/set` (when the
//! role has skills) → `model/list` → `thread/start` or `thread/resume`, then the first
//! queued prompt.

use std::io;

use serde_json::Value;

use super::models::{ModelState, choose_model};
use super::requests;
use super::state::{CodexState, Outgoing};
use super::text_field;
use crate::agent::protocol::AgentEvent;

/// Codex runs on whatever account the Codex CLI is signed in with (ChatGPT or an API
/// key); the studio does not ask which.
const AUTH_SOURCE: &str = "codex-cli-login";

impl CodexState {
    /// Send `initialize`; the rest of the handshake follows its response.
    pub(super) fn begin(&mut self) -> io::Result<()> {
        self.request(Outgoing::Initialize, requests::initialize_request)
    }

    pub(super) fn after_initialize(&mut self) -> Vec<AgentEvent> {
        if let Err(err) = self.write(requests::initialized_notification()) {
            return self.handshake_failed(&err.to_string());
        }
        // The roots last as long as this app-server, which serves this session alone, so
        // nothing is written to the researcher's Codex config.
        let Some(root) = self.config.skills.skills_root() else {
            return self.list_models();
        };
        let sent = self.request(Outgoing::SkillRoots, |id| {
            requests::skill_roots_request(id, &[root])
        });
        self.handshake_step(sent)
    }

    pub(super) fn list_models(&mut self) -> Vec<AgentEvent> {
        let sent = self.request(Outgoing::ModelList, requests::model_list_request);
        self.handshake_step(sent)
    }

    /// The session still starts, and the researcher is told it has no skills.
    pub(super) fn skill_roots_failed(&mut self, reason: &str) -> Vec<AgentEvent> {
        let mut events = vec![AgentEvent::Notice {
            text: format!(
                "Codex could not load this agent's skills ({reason}), so it works without them."
            ),
            error: true,
        }];
        events.extend(self.list_models());
        events
    }

    /// Check the wanted model against what this account offers before starting.
    pub(super) fn after_model_list(&mut self, result: &Value) -> Vec<AgentEvent> {
        let (models, notice) = choose_model(self.models.resolved.as_deref(), result);
        self.models = models;
        let mut events: Vec<AgentEvent> = notice
            .into_iter()
            .map(|text| AgentEvent::Notice { text, error: false })
            .collect();
        events.extend(self.open_thread(true));
        events
    }

    /// Without the list, the wanted model (or Codex's own default) is used unchecked.
    pub(super) fn model_list_failed(&mut self, reason: &str) -> Vec<AgentEvent> {
        let mut events = vec![AgentEvent::Notice {
            text: format!(
                "Codex could not list its models ({reason}), so the model is not checked \
                 before the session starts."
            ),
            error: false,
        }];
        events.extend(self.open_thread(true));
        events
    }

    pub(super) fn after_thread(&mut self, result: &Value) -> Vec<AgentEvent> {
        let thread_id = text_field(&result["thread"]["id"]);
        if thread_id.is_empty() {
            return self.handshake_failed("Codex opened a conversation without an id");
        }
        let model = result["model"].as_str().map(str::to_string);
        if self.models.resolved.is_none() {
            self.models.resolved.clone_from(&model);
        }
        self.thread_id = Some(thread_id.clone());
        let mut events = vec![AgentEvent::Init {
            session_id: thread_id,
            model: model
                .or_else(|| self.models.resolved.clone())
                .unwrap_or_default(),
            api_key_source: AUTH_SOURCE.to_string(),
        }];
        events.extend(self.flush_next_prompt());
        events
    }

    /// A saved conversation that cannot be resumed is replaced by a new one, and the
    /// researcher is told so rather than finding the history gone.
    pub(super) fn resume_failed(&mut self, reason: &str) -> Vec<AgentEvent> {
        self.config.codex_thread_id = None;
        let mut events = vec![AgentEvent::Notice {
            text: format!(
                "Codex could not resume the saved conversation ({reason}), so a new one \
                 was started."
            ),
            error: true,
        }];
        events.extend(self.open_thread(false));
        events
    }

    /// The session cannot go on: end the waiting turn with the reason.
    pub(super) fn handshake_failed(&mut self, reason: &str) -> Vec<AgentEvent> {
        self.queued_prompts.clear();
        vec![AgentEvent::TurnDone {
            is_error: true,
            text: format!("Codex could not start: {reason}"),
            cost_usd: 0.0,
        }]
    }

    fn open_thread(&mut self, allow_resume: bool) -> Vec<AgentEvent> {
        let ModelState { resolved, .. } = self.models.clone();
        let model = resolved.as_deref();
        let saved = self.config.codex_thread_id.clone().filter(|_| allow_resume);
        let config = self.config.clone();
        let sent = match saved {
            Some(thread_id) => self.request(Outgoing::ThreadResume, |id| {
                requests::thread_resume_request(id, &thread_id, &config, model)
            }),
            None => self.request(Outgoing::ThreadStart, |id| {
                requests::thread_start_request(id, &config, model)
            }),
        };
        self.handshake_step(sent)
    }

    fn handshake_step(&mut self, sent: io::Result<()>) -> Vec<AgentEvent> {
        match sent {
            Ok(()) => Vec::new(),
            Err(err) => self.handshake_failed(&err.to_string()),
        }
    }
}
