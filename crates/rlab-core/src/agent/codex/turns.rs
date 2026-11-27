//! Turns: starting, steering and interrupting them, and queueing prompts that arrive
//! before the thread exists or while a turn is still being started.

use std::io;

use serde_json::Value;

use super::requests;
use super::state::{CodexState, Outgoing, TurnState, write_failed};
use super::text_field;
use crate::agent::protocol::AgentEvent;

impl CodexState {
    /// Start a turn, steer the running one, or queue the prompt until either is possible.
    pub(super) fn send_user(&mut self, text: String) -> io::Result<()> {
        self.check_writer()?;
        let Some(thread_id) = self.thread_id.clone() else {
            self.queued_prompts.push_back(text);
            return Ok(());
        };
        match self.turn.clone() {
            TurnState::Idle => self.start_turn(&thread_id, text),
            TurnState::Starting { .. } => {
                self.queued_prompts.push_back(text);
                Ok(())
            }
            TurnState::Running { turn_id } => self
                .request(Outgoing::Steer { text: text.clone() }, |id| {
                    requests::turn_steer_request(id, &thread_id, &turn_id, &text)
                }),
        }
    }

    /// Stop the running turn. A turn still being started is stopped once Codex names it.
    pub(super) fn interrupt(&mut self) -> io::Result<()> {
        match &mut self.turn {
            TurnState::Idle => Ok(()),
            TurnState::Starting {
                interrupt_requested,
                ..
            } => {
                *interrupt_requested = true;
                Ok(())
            }
            TurnState::Running { turn_id } => {
                let turn_id = turn_id.clone();
                self.send_interrupt(&turn_id)
            }
        }
    }

    /// Use `model` for the turns that follow.
    pub(super) fn set_model(&mut self, model: &str) {
        let model = model.trim();
        self.models.resolved = (!model.is_empty()).then(|| model.to_string());
    }

    /// Follow `turn/started` and `turn/completed`; a finished turn lets the next queued
    /// prompt go.
    pub(super) fn track_turn(&mut self, method: &str, params: &Value) -> Vec<AgentEvent> {
        match method {
            "turn/started" => self.turn_named(text_field(&params["turn"]["id"])),
            "turn/completed" => {
                self.turn = TurnState::Idle;
                self.flush_next_prompt()
            }
            _ => Vec::new(),
        }
    }

    /// The `turn/start` response names the turn, often before `turn/started` arrives.
    /// A response for an older `turn/start` is ignored.
    pub(super) fn after_turn_start(&mut self, generation: u64, result: &Value) -> Vec<AgentEvent> {
        let turn = &result["turn"];
        let still_running = turn["status"].as_str().is_none_or(|s| s == "inProgress");
        if !still_running || !self.is_starting(generation) {
            return Vec::new();
        }
        self.turn_named(text_field(&turn["id"]))
    }

    pub(super) fn turn_start_failed(&mut self, generation: u64, reason: &str) -> Vec<AgentEvent> {
        if !self.is_starting(generation) {
            return Vec::new();
        }
        self.turn = TurnState::Idle;
        let mut events = vec![AgentEvent::TurnDone {
            is_error: true,
            text: format!("Codex could not start the turn: {reason}"),
            cost_usd: 0.0,
        }];
        events.extend(self.flush_next_prompt());
        events
    }

    /// Steering fails when the turn ended first; the message then starts the next turn
    /// instead of being lost.
    pub(super) fn steer_failed(&mut self, text: String) -> Vec<AgentEvent> {
        self.queued_prompts.push_front(text);
        self.flush_next_prompt()
    }

    pub(super) fn flush_next_prompt(&mut self) -> Vec<AgentEvent> {
        let Some(thread_id) = self.thread_id.clone() else {
            return Vec::new();
        };
        if self.turn != TurnState::Idle {
            return Vec::new();
        }
        let Some(next) = self.queued_prompts.pop_front() else {
            return Vec::new();
        };
        let sent = self.start_turn(&thread_id, next);
        write_failed(sent)
    }

    fn start_turn(&mut self, thread_id: &str, text: String) -> io::Result<()> {
        let effort = self.config.effort;
        let model = self.models.resolved.clone();
        let generation = self.turn_generation + 1;
        self.request(Outgoing::TurnStart { generation }, |id| {
            requests::turn_start_request(id, thread_id, &text, effort, model.as_deref())
        })?;
        self.turn_generation = generation;
        self.turn = TurnState::Starting {
            generation,
            interrupt_requested: false,
        };
        Ok(())
    }

    fn is_starting(&self, generation: u64) -> bool {
        matches!(self.turn, TurnState::Starting { generation: current, .. } if current == generation)
    }

    /// Record the running turn's id, sending an interrupt asked for while it started.
    fn turn_named(&mut self, turn_id: String) -> Vec<AgentEvent> {
        if turn_id.is_empty() {
            return Vec::new();
        }
        let interrupt_requested = matches!(
            self.turn,
            TurnState::Starting {
                interrupt_requested: true,
                ..
            }
        );
        self.turn = TurnState::Running {
            turn_id: turn_id.clone(),
        };
        if !interrupt_requested {
            return Vec::new();
        }
        let sent = self.send_interrupt(&turn_id);
        write_failed(sent)
    }

    fn send_interrupt(&mut self, turn_id: &str) -> io::Result<()> {
        let Some(thread_id) = self.thread_id.clone() else {
            return Ok(());
        };
        self.request(Outgoing::Interrupt, |id| {
            requests::turn_interrupt_request(id, &thread_id, turn_id)
        })
    }
}
