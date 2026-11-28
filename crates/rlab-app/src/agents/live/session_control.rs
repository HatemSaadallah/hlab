//! Starting, stopping and moving a live session: restarts, backend switches (which wait
//! for the current turn to end), snoozes, and messages that wait until the agent is free.

use rlab_core::agent::{AgentSession, registry};
use rlab_core::types::AgentBackend;

use super::{ChatItem, LiveSession, SwitchReason, unix_now};

/// A change that would cut off the agent's turn, so it waits until the turn ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deferred {
    /// Move the conversation to `target`.
    Backend {
        target: AgentBackend,
        reason: SwitchReason,
    },
    /// Restart on the same backend to pick up a new model or effort.
    Restart,
}

impl Deferred {
    /// For the chat and the substep header, e.g. "Switches to Codex when this turn ends".
    pub fn describe(&self) -> String {
        match self {
            Deferred::Backend { target, .. } => {
                format!("Switches to {} when this turn ends", target.label())
            }
            Deferred::Restart => "Restarts with the new settings when this turn ends".to_string(),
        }
    }
}

impl LiveSession {
    pub fn backend(&self) -> AgentBackend {
        self.config.agent_backend
    }

    pub fn running(&self) -> bool {
        self.session.is_some()
    }

    /// Running, not in a turn and not waiting on a permission: a restart cuts nothing off.
    pub fn between_turns(&self) -> bool {
        self.running() && self.busy_since.is_none() && self.pending.is_empty()
    }

    /// Between turns, and not stopped by a usage limit or snooze: ready for a message.
    pub fn is_idle(&self) -> bool {
        self.between_turns() && !self.limit_hit && self.snooze_until.is_none()
    }

    /// Close the subprocess to free its session slot while keeping the chat history
    /// and saved session id so the conversation can resume later.
    pub fn release_slot(&mut self) {
        self.session = None;
        self.busy_since = None;
        self.pending.clear();
    }

    pub(crate) fn session_mut(&mut self) -> Option<&mut AgentSession> {
        self.session.as_mut()
    }

    /// Restart the process on the same conversation, e.g. with another model.
    pub fn restart(&mut self, wake: impl Fn() + Send + 'static) -> Result<(), String> {
        self.session = None;
        self.load_conversation(self.backend())?;
        self.pending.clear();
        self.busy_since = None;
        self.limit_hit = false;
        self.snooze_until = None;
        let session = AgentSession::spawn(&self.config, wake)
            .map_err(|err| format!("cannot restart {}: {err}", self.backend().as_str()))?;
        self.session = Some(session);
        self.notice("Session restarted.", false);
        Ok(())
    }

    /// Point the session at `target`'s own saved conversation without starting anything;
    /// the next start or restart runs on `target`.
    pub fn set_backend(&mut self, target: AgentBackend) -> Result<(), String> {
        self.load_conversation(target)?;
        self.config.agent_backend = target;
        self.running_model = None;
        self.requested_model = None;
        self.usage = None;
        self.limit_hit = false;
        self.snooze_until = None;
        Ok(())
    }

    /// Load `backend`'s saved session id for this agent into the config.
    fn load_conversation(&mut self, backend: AgentBackend) -> Result<(), String> {
        let project = self.config.project.clone();
        match backend {
            AgentBackend::Claude => {
                match registry::claude_session(&project, &self.card_id)
                    .map_err(|e| e.to_string())?
                {
                    Some(id) => {
                        self.config.session_id = id;
                        self.config.resume = true;
                    }
                    None if !self.config.resume && self.backend() == AgentBackend::Claude => {
                        // Not confirmed yet: keep the id this start already uses.
                    }
                    None => {
                        self.config.session_id = registry::new_claude_session_id();
                        self.config.resume = false;
                    }
                }
            }
            AgentBackend::Codex => {
                let thread =
                    registry::codex_thread(&project, &self.card_id).map_err(|e| e.to_string())?;
                self.config.resume = thread.is_some();
                self.config.session_id = thread.clone().unwrap_or_default();
                self.config.codex_thread_id = thread;
            }
            AgentBackend::Agy => {
                let sid =
                    registry::agy_session(&project, &self.card_id).map_err(|e| e.to_string())?;
                self.config.resume = sid.is_some();
                self.config.session_id = sid.clone().unwrap_or_default();
                self.config.agy_session_id = sid;
            }
        }
        Ok(())
    }

    /// Move a running session to `target` now, resuming that backend's own conversation if
    /// it has one, and hand the work over with `handoff`. Callers only do this between
    /// turns, so nothing is cut off.
    pub fn switch_backend(
        &mut self,
        target: AgentBackend,
        handoff: &str,
        wake: impl Fn() + Send + 'static,
    ) -> Result<(), String> {
        self.session = None;
        self.pending.clear();
        self.busy_since = None;
        self.deferred = None;
        self.set_backend(target)?;
        let session = AgentSession::spawn(&self.config, wake)
            .map_err(|err| format!("cannot start {}: {err}", target.as_str()))?;
        self.session = Some(session);
        self.notice(
            &format!("Switched this session to {}.", target.label()),
            false,
        );
        self.send_automatic(handoff, &format!("Handed off to {}.", target.label()));
        Ok(())
    }

    /// Wait for the current turn to end, then apply `change`. A later change replaces an
    /// earlier one, except that a backend switch is not downgraded to a restart.
    pub fn defer(&mut self, change: Deferred) {
        if change == Deferred::Restart && matches!(self.deferred, Some(Deferred::Backend { .. })) {
            return;
        }
        self.notice(&format!("{}.", change.describe()), false);
        self.deferred = Some(change);
    }

    pub fn stop(&mut self) {
        self.session = None;
        self.busy_since = None;
        self.pending.clear();
        self.deferred = None;
        self.notice(
            "Session stopped. Start it again to resume the conversation.",
            false,
        );
    }

    /// Stop the process until `until` (Unix seconds); the agents resume it afterwards.
    pub fn snooze(&mut self, until: u64) {
        self.session = None;
        self.busy_since = None;
        self.pending.clear();
        self.snooze_until = Some(until);
        self.notice("Snoozed until the usage limit resets.", false);
    }

    /// Whether a snooze has run out, so the session should start again.
    pub fn snooze_over(&self) -> bool {
        self.snooze_until.is_some_and(|until| unix_now() >= until)
    }

    /// Send now if the agent is free, else keep the message until it is.
    pub fn send_when_free(&mut self, message: String, shown: ChatItem) {
        if self.is_idle() {
            self.deliver(&message, shown);
            return;
        }
        self.notice(
            "The agent is busy; this message goes to it when the current turn ends.",
            false,
        );
        self.outbox.push_back((message, shown));
    }

    /// Deliver the oldest waiting message if the agent is free.
    pub fn flush_outbox(&mut self) {
        if !self.is_idle() {
            return;
        }
        if let Some((message, shown)) = self.outbox.pop_front() {
            self.deliver(&message, shown);
        }
    }
}
