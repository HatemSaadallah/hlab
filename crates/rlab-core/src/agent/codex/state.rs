//! The session state shared by the studio side and the reader thread. It never does
//! I/O itself: lines go to the writer thread through a channel, so holding its lock
//! can never block on a full pipe.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use serde_json::Value;

use super::models::ModelState;
use super::notifications::NotificationMapper;
use super::pending::PendingReplies;
use super::server_requests::Resolution;
use crate::agent::protocol::AgentEvent;
use crate::agent::session::SessionConfig;

/// What a client request was, so its response (or error) is handled for what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Outgoing {
    Initialize,
    /// `skills/extraRoots/set`: the role's skills, for this app-server only.
    SkillRoots,
    ModelList,
    ThreadStart,
    ThreadResume,
    /// Which `turn/start` this was, so a late answer cannot name a newer turn.
    TurnStart {
        generation: u64,
    },
    /// Kept so the message can be sent again as a new turn if steering fails.
    Steer {
        text: String,
    },
    Interrupt,
}

/// Where the thread's current turn is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TurnState {
    Idle,
    /// `turn/start` number `generation` is written but Codex has not yet named the turn.
    Starting {
        generation: u64,
        interrupt_requested: bool,
    },
    Running {
        turn_id: String,
    },
}

/// The state's end of the writer thread. The writer sets `broken` when a write fails,
/// so prompts that would only be queued are refused too.
pub(super) struct LineSender {
    lines: Sender<String>,
    broken: Arc<AtomicBool>,
}

impl LineSender {
    pub(super) fn new(lines: Sender<String>, broken: Arc<AtomicBool>) -> Self {
        LineSender { lines, broken }
    }

    fn check(&self) -> io::Result<()> {
        if self.broken.load(Ordering::SeqCst) {
            return Err(writer_stopped());
        }
        Ok(())
    }

    fn send(&self, line: String) -> io::Result<()> {
        self.check()?;
        self.lines.send(line).map_err(|_| writer_stopped())
    }
}

fn writer_stopped() -> io::Error {
    io::Error::new(
        io::ErrorKind::BrokenPipe,
        "Codex is no longer reading input",
    )
}

pub(super) struct CodexState {
    writer: LineSender,
    pub(super) config: SessionConfig,
    next_id: u64,
    requests: HashMap<u64, Outgoing>,
    pub(super) models: ModelState,
    pub(super) thread_id: Option<String>,
    pub(super) turn: TurnState,
    /// Counts `turn/start` requests; see [`TurnState::Starting`].
    pub(super) turn_generation: u64,
    pub(super) queued_prompts: VecDeque<String>,
    pending_replies: PendingReplies,
    notifications: NotificationMapper,
}

impl CodexState {
    /// A fresh state; `writer` feeds the writer thread. Nothing is sent until
    /// [`CodexState::begin`].
    pub(super) fn new(config: &SessionConfig, writer: LineSender) -> Self {
        let wanted_model = config
            .codex_model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string);
        CodexState {
            writer,
            config: config.clone(),
            next_id: 0,
            requests: HashMap::new(),
            models: ModelState {
                resolved: wanted_model,
                account_default: None,
            },
            thread_id: None,
            turn: TurnState::Idle,
            turn_generation: 0,
            queued_prompts: VecDeque::new(),
            pending_replies: PendingReplies::default(),
            notifications: NotificationMapper::default(),
        }
    }

    /// Handle one message from Codex and return the events it produces.
    pub(super) fn handle_message(&mut self, message: &Value) -> Vec<AgentEvent> {
        let method = message.get("method").and_then(Value::as_str);
        let params = message.get("params").unwrap_or(&Value::Null);
        match (method, message.get("id")) {
            // A server request carries both `id` and `method`.
            (Some(method), Some(id)) => self.pending_replies.register(id.clone(), method, params),
            (Some(method), None) => self.notification(method, params),
            (None, Some(id)) => self.response(id, message),
            (None, None) => Vec::new(),
        }
    }

    /// Answer a pending server request. Unknown ids were already answered.
    pub(super) fn resolve(&mut self, request_id: &str, resolution: Resolution) -> io::Result<()> {
        match self.pending_replies.resolve(request_id, resolution) {
            Some(line) => self.write(line),
            None => Ok(()),
        }
    }

    /// Send a client request, remembering what it was for its response.
    pub(super) fn request(
        &mut self,
        kind: Outgoing,
        build: impl FnOnce(u64) -> String,
    ) -> io::Result<()> {
        self.next_id += 1;
        let id = self.next_id;
        self.write(build(id))?;
        self.requests.insert(id, kind);
        Ok(())
    }

    pub(super) fn write(&self, line: String) -> io::Result<()> {
        self.writer.send(line)
    }

    /// Fails once the writer thread has stopped.
    pub(super) fn check_writer(&self) -> io::Result<()> {
        self.writer.check()
    }

    fn notification(&mut self, method: &str, params: &Value) -> Vec<AgentEvent> {
        let mut events = self.notifications.map(method, params, &self.models);
        events.extend(self.track_turn(method, params));
        events
    }

    fn response(&mut self, id: &Value, message: &Value) -> Vec<AgentEvent> {
        let Some(kind) = id.as_u64().and_then(|id| self.requests.remove(&id)) else {
            return Vec::new();
        };
        match message.get("error") {
            Some(error) => {
                let reason = error["message"]
                    .as_str()
                    .unwrap_or("Codex request failed")
                    .to_string();
                self.request_failed(kind, &reason)
            }
            None => self.request_succeeded(kind, message.get("result").unwrap_or(&Value::Null)),
        }
    }

    fn request_succeeded(&mut self, kind: Outgoing, result: &Value) -> Vec<AgentEvent> {
        match kind {
            Outgoing::Initialize => self.after_initialize(),
            Outgoing::SkillRoots => self.list_models(),
            Outgoing::ModelList => self.after_model_list(result),
            Outgoing::ThreadStart | Outgoing::ThreadResume => self.after_thread(result),
            Outgoing::TurnStart { generation } => self.after_turn_start(generation, result),
            Outgoing::Steer { .. } | Outgoing::Interrupt => Vec::new(),
        }
    }

    fn request_failed(&mut self, kind: Outgoing, reason: &str) -> Vec<AgentEvent> {
        match kind {
            Outgoing::Initialize | Outgoing::ThreadStart => self.handshake_failed(reason),
            Outgoing::SkillRoots => self.skill_roots_failed(reason),
            Outgoing::ModelList => self.model_list_failed(reason),
            Outgoing::ThreadResume => self.resume_failed(reason),
            Outgoing::TurnStart { generation } => self.turn_start_failed(generation, reason),
            Outgoing::Steer { text } => self.steer_failed(text),
            // The turn has usually just ended on its own; there is nothing to stop.
            Outgoing::Interrupt => Vec::new(),
        }
    }
}

/// An event for a write that failed while handling Codex's messages, where no caller
/// can receive the error.
pub(super) fn write_failed(result: io::Result<()>) -> Vec<AgentEvent> {
    match result {
        Ok(()) => Vec::new(),
        Err(err) => vec![AgentEvent::Notice {
            text: format!("Could not send to Codex: {err}"),
            error: true,
        }],
    }
}
