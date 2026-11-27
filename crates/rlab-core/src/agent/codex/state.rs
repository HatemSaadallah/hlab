//! The session state shared by the studio side and the reader thread. It never does
//! I/O itself: lines go to the writer thread through a channel, so holding its lock
//! can never block on a full pipe.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::mpsc::Sender;

use serde_json::Value;

use super::models::ModelState;
use super::notifications::NotificationMapper;
use super::server_requests::{self, Resolution, ServerReplyTarget};
use crate::agent::protocol::AgentEvent;
use crate::agent::session::SessionConfig;

/// What a client request was, so its response (or error) is handled for what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Outgoing {
    Initialize,
    ModelList,
    ThreadStart,
    ThreadResume,
    TurnStart,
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
    /// `turn/start` is written but Codex has not yet named the turn.
    Starting {
        interrupt_requested: bool,
    },
    Running {
        turn_id: String,
    },
}

pub(super) struct CodexState {
    writer: Sender<String>,
    pub(super) config: SessionConfig,
    next_id: u64,
    requests: HashMap<u64, Outgoing>,
    pub(super) models: ModelState,
    pub(super) thread_id: Option<String>,
    pub(super) turn: TurnState,
    pub(super) queued_prompts: VecDeque<String>,
    pending_replies: HashMap<String, ServerReplyTarget>,
    notifications: NotificationMapper,
}

impl CodexState {
    /// A fresh state; `writer` feeds the writer thread. Nothing is sent until
    /// [`CodexState::begin`].
    pub(super) fn new(config: &SessionConfig, writer: Sender<String>) -> Self {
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
            queued_prompts: VecDeque::new(),
            pending_replies: HashMap::new(),
            notifications: NotificationMapper::default(),
        }
    }

    /// Handle one message from Codex and return the events it produces.
    pub(super) fn handle_message(&mut self, message: &Value) -> Vec<AgentEvent> {
        let method = message.get("method").and_then(Value::as_str);
        let params = message.get("params").unwrap_or(&Value::Null);
        match (method, message.get("id")) {
            // A server request carries both `id` and `method`.
            (Some(method), Some(id)) => vec![self.server_request(id.clone(), method, params)],
            (Some(method), None) => self.notification(method, params),
            (None, Some(id)) => self.response(id, message),
            (None, None) => Vec::new(),
        }
    }

    /// Answer a pending server request. Unknown ids were already answered.
    pub(super) fn resolve(&mut self, request_id: &str, resolution: Resolution) -> io::Result<()> {
        let Some(target) = self.pending_replies.remove(request_id) else {
            return Ok(());
        };
        self.write(server_requests::reply(&target, resolution))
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
        self.writer.send(line).map_err(|_| {
            io::Error::new(
                io::ErrorKind::BrokenPipe,
                "Codex is no longer reading input",
            )
        })
    }

    fn server_request(&mut self, rpc_id: Value, method: &str, params: &Value) -> AgentEvent {
        let (event, target) = server_requests::parse_server_request(rpc_id, method, params);
        let request_id = match &event {
            AgentEvent::Permission(request) => Some(request.request_id.clone()),
            AgentEvent::UnsupportedRequest { request_id, .. } => Some(request_id.clone()),
            _ => None,
        };
        if let Some(request_id) = request_id {
            self.pending_replies.insert(request_id, target);
        }
        event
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
            Outgoing::ModelList => self.after_model_list(result),
            Outgoing::ThreadStart | Outgoing::ThreadResume => self.after_thread(result),
            Outgoing::TurnStart => self.after_turn_start(result),
            Outgoing::Steer { .. } | Outgoing::Interrupt => Vec::new(),
        }
    }

    fn request_failed(&mut self, kind: Outgoing, reason: &str) -> Vec<AgentEvent> {
        match kind {
            Outgoing::Initialize | Outgoing::ThreadStart => self.handshake_failed(reason),
            Outgoing::ModelList => self.model_list_failed(reason),
            Outgoing::ThreadResume => self.resume_failed(reason),
            Outgoing::TurnStart => self.turn_start_failed(reason),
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
