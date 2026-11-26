//! A live agent session for one card: the running `claude` process, the chat as the
//! studio shows it, and the trace events it records while the agent works.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rlab_core::agent::{
    AgentEvent, AgentSession, Backend, LimitStatus, PermissionRequest, SessionConfig, Usage,
    prompt, registry,
};
use rlab_core::card::Card;
use rlab_core::playbook::Playbook;
use rlab_core::trace::{self, Role, TraceEvent, TraceKind};
use serde_json::Value;

pub const ASK_TOOL: &str = "mcp__rlab__ask_user";
pub const COMPLETE_TOOL: &str = "mcp__rlab__complete_step";
pub const BLOCKED_TOOL: &str = "mcp__rlab__report_blocked";
const RESUME_MESSAGE: &str = "The usage limit has reset. Continue where you left off.";

pub enum ChatItem {
    User(String),
    Agent(String),
    Tool {
        id: String,
        name: String,
        summary: String,
        result: Option<(String, bool)>,
    },
    Question {
        text: String,
        answer: String,
    },
    Notice {
        text: String,
        error: bool,
    },
}

pub struct LiveSession {
    pub card_id: String,
    pub config: SessionConfig,
    session: Option<AgentSession>,
    pub chat: Vec<ChatItem>,
    /// Requests waiting for the researcher, oldest first. The agent may ask several
    /// things at once, and each needs its own answer.
    pub pending: VecDeque<PermissionRequest>,
    pub busy: bool,
    pub usage: Option<Usage>,
    pub limit_hit: bool,
    pub snooze_until: Option<u64>,
    pub cost_usd: f64,
    pub draft: String,
    pub answer_draft: String,
}

/// Where to find the binaries the session needs.
pub fn rlab_binary() -> PathBuf {
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("rlab")));
    sibling
        .filter(|path| path.exists())
        .unwrap_or_else(|| PathBuf::from("rlab"))
}

impl LiveSession {
    pub fn start(
        root: &Path,
        card: &Card,
        playbook: &Playbook,
        model: Option<String>,
        backend: Backend,
        wake: impl Fn() + Send + 'static,
    ) -> Result<LiveSession, String> {
        let (session_id, resume) =
            registry::session_for(root, &card.meta.id).map_err(|err| err.to_string())?;
        let config = SessionConfig {
            claude: PathBuf::from("claude"),
            rlab: rlab_binary(),
            project: root.to_path_buf(),
            card_id: card.meta.id.clone(),
            session_id,
            resume,
            model,
            backend,
            system_prompt: prompt::render(card, playbook),
        };
        let session = AgentSession::spawn(&config, wake)
            .map_err(|err| format!("cannot start claude: {err}"))?;
        let note = if resume {
            "Resumed this card's session."
        } else {
            "Started a new session for this card."
        };
        Ok(LiveSession {
            card_id: card.meta.id.clone(),
            config,
            session: Some(session),
            chat: vec![ChatItem::Notice {
                text: note.to_string(),
                error: false,
            }],
            pending: VecDeque::new(),
            busy: false,
            usage: None,
            limit_hit: false,
            snooze_until: None,
            cost_usd: 0.0,
            draft: String::new(),
            answer_draft: String::new(),
        })
    }

    /// Rebuild the visible chat from the card's trace, for a resumed session.
    pub fn replay(&mut self, trace: &[TraceEvent]) {
        let mut history = Vec::new();
        for event in trace {
            let item = match &event.kind {
                TraceKind::Message { summary, .. } => ChatItem::Agent(summary.clone()),
                TraceKind::ToolCall { tool, summary, .. } => ChatItem::Tool {
                    id: String::new(),
                    name: tool.clone(),
                    summary: summary.clone(),
                    result: Some((String::new(), false)),
                },
                TraceKind::Question { text, answer } => ChatItem::Question {
                    text: text.clone(),
                    answer: answer.clone().unwrap_or_default(),
                },
                TraceKind::StepEntered => ChatItem::Notice {
                    text: format!("Step {}", event.step),
                    error: false,
                },
                _ => continue,
            };
            history.push(item);
        }
        if history.is_empty() {
            return;
        }
        history.push(ChatItem::Notice {
            text: "History above is from the trace.".to_string(),
            error: false,
        });
        history.append(&mut self.chat);
        self.chat = history;
    }

    pub fn running(&self) -> bool {
        self.session.is_some()
    }

    /// Restart the process on the same conversation, e.g. with another model or backend.
    pub fn restart(&mut self, wake: impl Fn() + Send + 'static) -> Result<(), String> {
        self.session = None;
        self.config.resume = true;
        self.pending.clear();
        self.busy = false;
        self.limit_hit = false;
        self.snooze_until = None;
        let session = AgentSession::spawn(&self.config, wake)
            .map_err(|err| format!("cannot restart claude: {err}"))?;
        self.session = Some(session);
        self.notice("Session restarted.", false);
        Ok(())
    }

    pub fn stop(&mut self) {
        self.session = None;
        self.busy = false;
        self.pending.clear();
        self.notice(
            "Session stopped. Start it again to resume the conversation.",
            false,
        );
    }

    /// Stop the process until `until` (Unix seconds); `tick` resumes it afterwards.
    pub fn snooze(&mut self, until: u64) {
        self.session = None;
        self.busy = false;
        self.pending.clear();
        self.snooze_until = Some(until);
        self.notice("Snoozed until the usage limit resets.", false);
    }

    pub fn send(&mut self, text: &str) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        match session.send_user(text) {
            Ok(()) => {
                self.chat.push(ChatItem::User(text.to_string()));
                self.busy = true;
            }
            Err(err) => self.notice(&format!("Could not send: {err}"), true),
        }
    }

    pub fn interrupt(&mut self) {
        if let Some(session) = self.session.as_mut()
            && let Err(err) = session.interrupt()
        {
            self.notice(&format!("Could not interrupt: {err}"), true);
        }
    }

    /// Answer the pending permission request. For `ask_user`, `answer` is the
    /// researcher's answer and goes back to the agent inside the tool input.
    pub fn resolve(&mut self, allow: bool, answer: Option<String>, trace_path: &Path, step: &str) {
        let Some(request) = self.pending.pop_front() else {
            return;
        };
        let Some(session) = self.session.as_mut() else {
            return;
        };
        self.answer_draft.clear();
        let mut input = request.input.clone();
        if let (Some(answer), Some(fields)) = (&answer, input.as_object_mut()) {
            fields.insert("answer".to_string(), Value::String(answer.clone()));
        }
        let sent = if allow {
            session.allow(&request.request_id, &input)
        } else {
            session.deny(&request.request_id, "The researcher declined this.")
        };
        if let Err(err) = sent {
            self.notice(&format!("Could not answer the agent: {err}"), true);
            return;
        }
        if let Some(answer) = answer {
            let text = request.input["question"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            self.chat.push(ChatItem::Question {
                text: text.clone(),
                answer: answer.clone(),
            });
            let event = TraceKind::Question {
                text,
                answer: Some(answer),
            };
            self.record(trace_path, step, event);
        }
    }

    /// Wake up after a snooze once the limit has reset.
    pub fn tick(&mut self, wake: impl Fn() + Send + 'static) {
        let Some(until) = self.snooze_until else {
            return;
        };
        if unix_now() < until {
            return;
        }
        match self.restart(wake) {
            Ok(()) => self.send(RESUME_MESSAGE),
            Err(err) => self.notice(&err, true),
        }
    }

    /// Apply every event the agent produced since the last frame. Returns true when the
    /// project files may have changed and the studio should reload.
    pub fn pump(&mut self, root: &Path, trace_path: &Path, step: &str) -> bool {
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        let events: Vec<AgentEvent> = session.events.try_iter().collect();
        // Any event may have written the trace or the card, so the studio reloads.
        let mut reload = !events.is_empty();
        for event in events {
            reload |= self.apply(event, root, trace_path, step);
        }
        reload
    }

    fn apply(&mut self, event: AgentEvent, root: &Path, trace_path: &Path, step: &str) -> bool {
        match event {
            AgentEvent::Init { model, .. } => {
                self.notice(&format!("Connected · model {model}"), false);
            }
            AgentEvent::Text { uuid, text } => {
                let summary = first_line(&text, 100);
                self.chat.push(ChatItem::Agent(text));
                let session = self.config.session_id.clone();
                self.record(
                    trace_path,
                    step,
                    TraceKind::Message {
                        session,
                        uuid,
                        role: Role::Agent,
                        summary,
                    },
                );
            }
            AgentEvent::ToolUse {
                uuid,
                id,
                name,
                input,
            } => {
                let summary = tool_summary(&name, &input, root);
                self.chat.push(ChatItem::Tool {
                    id,
                    name: name.clone(),
                    summary: summary.clone(),
                    result: None,
                });
                let session = self.config.session_id.clone();
                self.record(
                    trace_path,
                    step,
                    TraceKind::ToolCall {
                        session,
                        uuid,
                        tool: name,
                        summary,
                    },
                );
            }
            AgentEvent::ToolResult {
                tool_use_id,
                text,
                is_error,
                file_path,
            } => {
                return self.tool_result(
                    &tool_use_id,
                    text,
                    is_error,
                    file_path,
                    root,
                    trace_path,
                    step,
                );
            }
            AgentEvent::Permission(request) => self.permission(request),
            AgentEvent::UnsupportedRequest {
                request_id,
                subtype,
            } => {
                if let Some(session) = self.session.as_mut() {
                    let _ = session.decline(&request_id, &subtype);
                }
            }
            AgentEvent::Usage(usage) => {
                self.limit_hit |= usage.status == LimitStatus::Rejected;
                self.usage = Some(usage);
            }
            AgentEvent::TurnDone {
                is_error,
                text,
                cost_usd,
            } => {
                self.busy = false;
                self.cost_usd += cost_usd;
                if is_error {
                    self.limit_hit |= text.to_lowercase().contains("limit");
                    self.notice(&text, true);
                }
                return true;
            }
            AgentEvent::Exited { stderr_tail, .. } => {
                self.session = None;
                self.busy = false;
                let detail = if stderr_tail.is_empty() {
                    String::new()
                } else {
                    format!(": {stderr_tail}")
                };
                self.notice(
                    &format!("The agent process exited{detail}"),
                    !stderr_tail.is_empty(),
                );
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn tool_result(
        &mut self,
        tool_use_id: &str,
        text: String,
        is_error: bool,
        file_path: Option<String>,
        root: &Path,
        trace_path: &Path,
        step: &str,
    ) -> bool {
        let mut tool_name = String::new();
        for item in self.chat.iter_mut().rev() {
            if let ChatItem::Tool {
                id, name, result, ..
            } = item
                && id == tool_use_id
            {
                *result = Some((first_line(&text, 400), is_error));
                tool_name = name.clone();
                break;
            }
        }
        if let Some(path) = file_path.filter(|_| !is_error) {
            self.record_file(Path::new(&path), root, trace_path, step);
        }
        tool_name == COMPLETE_TOOL || tool_name == BLOCKED_TOOL
    }

    fn record_file(&mut self, path: &Path, root: &Path, trace_path: &Path, step: &str) {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string();
        match rlab_core::workflow::hash_file(path) {
            Ok(sha256) => self.record(
                trace_path,
                step,
                TraceKind::FileProduced {
                    path: relative,
                    sha256,
                },
            ),
            Err(err) => self.notice(&format!("Could not hash {relative}: {err}"), true),
        }
    }

    fn permission(&mut self, request: PermissionRequest) {
        // Completing a step is checked by rlab itself, and blocking only stops work, so
        // neither needs the researcher's approval.
        if (request.tool_name == COMPLETE_TOOL || request.tool_name == BLOCKED_TOOL)
            && let Some(session) = self.session.as_mut()
        {
            if let Err(err) = session.allow(&request.request_id, &request.input) {
                self.notice(&format!("Could not answer the agent: {err}"), true);
            }
            return;
        }
        if self.pending.is_empty() {
            self.answer_draft.clear();
        }
        self.pending.push_back(request);
    }

    fn record(&mut self, trace_path: &Path, step: &str, kind: TraceKind) {
        let event = TraceEvent::now(&self.card_id, step, kind);
        if let Err(err) = trace::append(trace_path, &event) {
            self.notice(&format!("Could not write the trace: {err}"), true);
        }
    }

    pub fn notice(&mut self, text: &str, error: bool) {
        self.chat.push(ChatItem::Notice {
            text: text.to_string(),
            error,
        });
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn first_line(text: &str, max: usize) -> String {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    if line.chars().count() <= max {
        return line.to_string();
    }
    let cut: String = line.chars().take(max).collect();
    format!("{cut}…")
}

/// One line describing a tool call, e.g. the command or the file it touches.
fn tool_summary(name: &str, input: &Value, root: &Path) -> String {
    let field = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    match name {
        "Bash" => field("command"),
        "Read" | "Write" | "Edit" | "NotebookEdit" => {
            let path = field("file_path");
            Path::new(&path)
                .strip_prefix(root)
                .map_or(path.clone(), |relative| relative.display().to_string())
        }
        "Grep" | "Glob" => field("pattern"),
        ASK_TOOL => field("question"),
        COMPLETE_TOOL => format!("step {}", field("step")),
        _ => first_line(&input.to_string(), 80),
    }
}
