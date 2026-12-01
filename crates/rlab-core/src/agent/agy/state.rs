//! What one AGY session remembers between messages: the requests Assay has sent and is
//! waiting on, the requests AGY (or the studio bridge) sent that the studio has not
//! answered yet, and the current turn.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::process::ChildStdin;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::bridge::{BridgeReply, StudioCall};
use super::form::QuestionForm;
use super::protocol::{self, OpenMethod};
use crate::agent::protocol::{AgentEvent, PermissionRequest, TokenUsage};
use crate::agent::session::{ASK_USER_TOOL, SessionConfig};

/// What a studio tool call hears when its turn was cancelled.
pub const INTERRUPTED: &str = "The researcher interrupted the turn.";

/// A request Assay sent to AGY, by what its response means.
#[derive(Debug, Clone, PartialEq)]
pub enum Sent {
    Initialize,
    /// Opening a conversation; resume and load carry the saved session id.
    Open {
        method: OpenMethod,
        session_id: Option<String>,
    },
    SetMode(String),
    SetModel(String),
    Prompt,
}

/// A request the studio still has to answer, by the id the studio answers it with.
pub enum Waiting {
    /// `session/request_permission`; the option ids are the ACP `*_once` kinds.
    Permission {
        rpc_id: Value,
        allow_once: Option<String>,
        reject_once: Option<String>,
    },
    /// One question of an `elicitation/create` form from AGY's own `ask_question`.
    Question { form_id: u64, index: usize },
    /// A studio tool call from `rlab mcp`, through the bridge.
    Studio(StudioCall),
}

/// A question form whose questions the studio answers one at a time; AGY gets one
/// reply once every question is answered or declined.
pub struct PendingForm {
    rpc_id: Value,
    form: QuestionForm,
    answers: Vec<Option<String>>,
    open: usize,
}

/// Sends events to the studio and wakes its UI; shared with the bridge thread.
#[derive(Clone)]
pub struct Emitter {
    sender: Sender<AgentEvent>,
    wake: Arc<Mutex<Box<dyn Fn() + Send>>>,
}

impl Emitter {
    pub fn new(sender: Sender<AgentEvent>, wake: impl Fn() + Send + 'static) -> Emitter {
        Emitter {
            sender,
            wake: Arc::new(Mutex::new(Box::new(wake))),
        }
    }

    /// Send `events` and wake the studio. `false` once the studio has gone away.
    pub fn emit(&self, events: Vec<AgentEvent>) -> bool {
        if events.is_empty() {
            return true;
        }
        for event in events {
            if self.sender.send(event).is_err() {
                return false;
            }
        }
        (self.wake.lock().expect("wake lock"))();
        true
    }
}

pub struct AgyState {
    stdin: ChildStdin,
    pub config: SessionConfig,
    next_id: u64,
    pub sent: HashMap<u64, Sent>,
    pub session_id: Option<String>,
    /// Why no conversation could be opened; prompts fail with it.
    pub open_error: Option<String>,
    /// While a `session/load` replays history, its updates are dropped.
    pub replaying: bool,
    pub active_prompt: Option<u64>,
    pub text_buffer: String,
    text_seq: u64,
    pub queued_prompts: VecDeque<String>,
    pub waiting: HashMap<String, Waiting>,
    next_waiting: u64,
    forms: HashMap<u64, PendingForm>,
    next_form: u64,
    /// Between `session/cancel` and the end of the turn, new requests from the
    /// cancelled turn are answered as cancelled instead of reaching the studio.
    pub cancelling: bool,
    pub studio_socket: Option<PathBuf>,
    /// Cumulative tokens already emitted for this AGY session, so each turn emits a delta.
    pub reported_tokens: TokenUsage,
}

impl AgyState {
    pub fn new(stdin: ChildStdin, config: SessionConfig) -> AgyState {
        AgyState {
            stdin,
            config,
            next_id: 0,
            sent: HashMap::new(),
            session_id: None,
            open_error: None,
            replaying: false,
            active_prompt: None,
            text_buffer: String::new(),
            text_seq: 0,
            queued_prompts: VecDeque::new(),
            waiting: HashMap::new(),
            next_waiting: 0,
            forms: HashMap::new(),
            next_form: 0,
            cancelling: false,
            studio_socket: None,
            reported_tokens: TokenUsage::default(),
        }
    }

    pub fn write_line(&mut self, line: &str) -> std::io::Result<()> {
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()
    }

    /// Send a request built for a fresh id, remembering what it was for.
    pub fn request(
        &mut self,
        kind: Sent,
        build: impl FnOnce(u64) -> String,
    ) -> std::io::Result<u64> {
        self.next_id += 1;
        let id = self.next_id;
        self.write_line(&build(id))?;
        self.sent.insert(id, kind);
        Ok(id)
    }

    /// Remember a request the studio must answer; returns the id it answers with.
    pub fn wait_for_studio(&mut self, prefix: &str, waiting: Waiting) -> String {
        self.next_waiting += 1;
        let key = format!("{prefix}:{}", self.next_waiting);
        self.waiting.insert(key.clone(), waiting);
        key
    }

    /// Remember a form; returns one studio request per question.
    pub fn ask_form(&mut self, rpc_id: Value, form: QuestionForm) -> Vec<PermissionRequest> {
        self.next_form += 1;
        let form_id = self.next_form;
        let inputs = form.studio_inputs();
        let pending = PendingForm {
            rpc_id,
            answers: vec![None; inputs.len()],
            open: inputs.len(),
            form,
        };
        self.forms.insert(form_id, pending);
        let mut requests = Vec::new();
        for (index, input) in inputs.into_iter().enumerate() {
            let request_id = self.wait_for_studio("ask", Waiting::Question { form_id, index });
            requests.push(PermissionRequest {
                request_id,
                tool_name: ASK_USER_TOOL.to_string(),
                display_name: "Question".to_string(),
                input,
            });
        }
        requests
    }

    /// Record one answer (`None`: declined). The last one sends the form's reply:
    /// `accept` with what was answered, or `decline` when nothing was.
    pub fn answer_question(
        &mut self,
        form_id: u64,
        index: usize,
        answer: Option<String>,
    ) -> std::io::Result<()> {
        let Some(pending) = self.forms.get_mut(&form_id) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "AGY is no longer waiting on this question",
            ));
        };
        pending.answers[index] = answer;
        pending.open -= 1;
        if pending.open > 0 {
            return Ok(());
        }
        let pending = self.forms.remove(&form_id).expect("form is pending");
        let line = if pending.answers.iter().any(Option::is_some) {
            let content = pending.form.content(&pending.answers);
            protocol::elicitation_reply(&pending.rpc_id, "accept", Some(content))
        } else {
            protocol::elicitation_reply(&pending.rpc_id, "decline", None)
        };
        self.write_line(&line)
    }

    pub fn open_session(
        &mut self,
        method: OpenMethod,
        session_id: Option<String>,
    ) -> std::io::Result<()> {
        self.replaying = method == OpenMethod::Load;
        let config = self.config.clone();
        let socket = self.studio_socket.clone();
        let kind = Sent::Open {
            method,
            session_id: session_id.clone(),
        };
        self.request(kind, |id| {
            protocol::session_open_request(
                id,
                method,
                session_id.as_deref(),
                &config,
                socket.as_deref(),
            )
        })?;
        Ok(())
    }

    pub fn send_or_queue(&mut self, text: String) -> std::io::Result<()> {
        if let Some(reason) = &self.open_error {
            return Err(std::io::Error::other(format!(
                "AGY has no conversation open: {reason}"
            )));
        }
        let Some(sid) = self.session_id.clone() else {
            self.queued_prompts.push_back(text);
            return Ok(());
        };
        if self.active_prompt.is_some() {
            self.queued_prompts.push_back(text);
            return Ok(());
        }
        let id = self.request(Sent::Prompt, |id| {
            protocol::session_prompt_request(id, &sid, &text)
        })?;
        self.active_prompt = Some(id);
        self.cancelling = false;
        Ok(())
    }

    pub fn flush_next_prompt(&mut self) -> std::io::Result<()> {
        if self.active_prompt.is_some() || self.session_id.is_none() {
            return Ok(());
        }
        if let Some(next) = self.queued_prompts.pop_front() {
            self.send_or_queue(next)?;
        }
        Ok(())
    }

    pub fn take_buffered_text(&mut self) -> Option<AgentEvent> {
        if self.text_buffer.trim().is_empty() {
            self.text_buffer.clear();
            return None;
        }
        self.text_seq += 1;
        let text = std::mem::take(&mut self.text_buffer);
        Some(AgentEvent::Text {
            uuid: format!("agy-msg-{}", self.text_seq),
            text,
        })
    }

    /// End the current turn (or the queued ones) with an error: keep what the agent
    /// already said, drop messages that would have run after it, and say so.
    pub fn fail_turn(&mut self, text: String) -> Vec<AgentEvent> {
        self.active_prompt = None;
        let mut events: Vec<AgentEvent> = self.take_buffered_text().into_iter().collect();
        let dropped = self.queued_prompts.len();
        self.queued_prompts.clear();
        if dropped > 0 {
            events.push(AgentEvent::Notice {
                text: format!("{dropped} queued message(s) were not sent to AGY."),
                error: true,
            });
        }
        events.extend(super::quota::quota_event(&text));
        events.push(AgentEvent::TurnDone {
            is_error: true,
            text,
            cost_usd: 0.0,
        });
        events
    }

    /// A write to AGY failed while handling a message: the turn cannot go on.
    pub fn write_failed(&mut self, what: &str, err: &std::io::Error) -> Vec<AgentEvent> {
        self.fail_turn(format!("Could not send {what} to AGY: {err}"))
    }

    /// Answer every request still waiting on the studio as cancelled, as ACP requires
    /// once a turn is cancelled. Returns the first write error, after trying them all.
    pub fn cancel_waiting(&mut self) -> std::io::Result<()> {
        let mut first_error = None;
        for (_, waiting) in std::mem::take(&mut self.waiting) {
            if let Err(err) = self.cancel_one(waiting) {
                first_error.get_or_insert(err);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    fn cancel_one(&mut self, waiting: Waiting) -> std::io::Result<()> {
        match waiting {
            Waiting::Permission { rpc_id, .. } => {
                self.write_line(&protocol::permission_cancelled(&rpc_id))
            }
            Waiting::Question { form_id, .. } => match self.forms.remove(&form_id) {
                Some(form) => {
                    self.write_line(&protocol::elicitation_reply(&form.rpc_id, "cancel", None))
                }
                // Another question of the same form already cancelled it.
                None => Ok(()),
            },
            Waiting::Studio(call) => call.answer(&BridgeReply::Denied {
                message: INTERRUPTED.to_string(),
            }),
        }
    }
}
