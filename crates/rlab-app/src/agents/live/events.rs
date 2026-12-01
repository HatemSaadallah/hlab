//! Turning the agent's events into chat items and trace events.

use std::path::Path;

use rlab_core::agent::{AgentEvent, LimitStatus, PermissionRequest, registry};
use rlab_core::project::trace::{Role, TraceEvent, TraceKind};
use rlab_core::types::AgentBackend;

use super::{BLOCKED_TOOL, COMPLETE_TOOL, ChatItem, LiveSession, PROPOSE_TOOL};
use crate::agents::summaries::{clip_text, first_line, tool_input_detail, tool_summary};

/// What Claude Code prints when asked to resume a conversation it does not have.
const NO_CONVERSATION: &str = "No conversation found with session ID";

impl LiveSession {
    pub(super) fn apply(
        &mut self,
        event: AgentEvent,
        root: &Path,
        trace_path: &Path,
        step: &str,
    ) -> bool {
        self.last_event = Some(std::time::Instant::now());
        match event {
            AgentEvent::Init {
                session_id, model, ..
            } => {
                if self.config.agent_backend == AgentBackend::Claude && !session_id.is_empty() {
                    self.confirm_claude_session(&session_id);
                } else if self.config.agent_backend == AgentBackend::Codex && !session_id.is_empty()
                {
                    self.config.codex_thread_id = Some(session_id.clone());
                    self.config.session_id = session_id.clone();
                    if let Err(err) = registry::save_codex_thread(
                        &self.config.project,
                        &self.card_id,
                        &session_id,
                    ) {
                        self.notice(&format!("Could not save Codex thread id: {err}"), true);
                    }
                } else if self.config.agent_backend == AgentBackend::Agy && !session_id.is_empty() {
                    self.config.agy_session_id = Some(session_id.clone());
                    self.config.session_id = session_id.clone();
                    if let Err(err) =
                        registry::save_agy_session(&self.config.project, &self.card_id, &session_id)
                    {
                        self.notice(&format!("Could not save AGY session id: {err}"), true);
                    }
                }
                self.notice(
                    &format!(
                        "Connected ({}) · model {model}",
                        self.config.agent_backend.label()
                    ),
                    false,
                );
                self.running_model = Some(model);
                self.requested_model = None;
            }
            AgentEvent::Text { uuid, text } => {
                let summary = first_line(&text, 100);
                self.chat.push(ChatItem::Agent(text.clone()));
                let session = self.config.session_id.clone();
                self.record(
                    trace_path,
                    step,
                    TraceKind::Message {
                        session,
                        uuid,
                        role: Role::Agent,
                        summary,
                        text: Some(text),
                    },
                );
            }
            AgentEvent::ToolUse {
                uuid,
                id,
                name,
                input,
                parent,
            } => {
                let summary = tool_summary(&name, &input, root);
                let full_input = tool_input_detail(&name, &input, &summary);
                if name == SHELL_TOOL {
                    self.shell_started.insert(id.clone(), unix_ms());
                }
                self.chat.push(ChatItem::Tool {
                    id: id.clone(),
                    name: name.clone(),
                    summary: summary.clone(),
                    input: full_input,
                    result: None,
                    nested: parent.is_some(),
                });
                let session = self.config.session_id.clone();
                self.record(
                    trace_path,
                    step,
                    TraceKind::ToolCall {
                        session,
                        uuid,
                        id: Some(id),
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
            AgentEvent::Tokens(tokens) => {
                if !tokens.is_empty() {
                    self.record(
                        trace_path,
                        step,
                        TraceKind::Tokens {
                            input: tokens.input,
                            output: tokens.output,
                            cache_read: tokens.cache_read,
                            cache_write: tokens.cache_write,
                            cost_usd: 0.0,
                        },
                    );
                }
            }
            AgentEvent::TurnDone {
                is_error,
                text,
                cost_usd,
            } => {
                self.busy_since = None;
                self.cost_usd += cost_usd;
                self.leave_pending_open();
                self.confirm_requested_model(is_error, &text);
                if is_error {
                    self.limit_hit |= text.to_lowercase().contains("limit");
                    self.notice(&text, true);
                } else {
                    self.turn_ended = true;
                }
                return true;
            }
            AgentEvent::Notice { text, error } => self.notice(&text, error),
            AgentEvent::Exited { stderr_tail, .. } => {
                self.session = None;
                self.busy_since = None;
                if self.missing_claude_conversation(&stderr_tail) {
                    return true;
                }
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
        let clipped = clip_text(&text, 4000);
        for item in self.chat.iter_mut().rev() {
            if let ChatItem::Tool {
                id, name, result, ..
            } = item
                && id == tool_use_id
            {
                *result = Some((clipped.clone(), is_error));
                tool_name = name.clone();
                break;
            }
        }
        if !tool_use_id.is_empty() && (is_error || !clipped.is_empty()) {
            self.record(
                trace_path,
                step,
                TraceKind::ToolResult {
                    tool_use_id: tool_use_id.to_string(),
                    output: clip_text(&text, 2000),
                    is_error,
                },
            );
        }
        if let Some(path) = file_path.filter(|_| !is_error) {
            self.record_file(Path::new(&path), root, trace_path, step);
        }
        if let Some(started) = self.shell_started.remove(tool_use_id) {
            self.record_shell_changes(started, root, trace_path, step);
        }
        // AGY gets no `ask_user` tool, so its hint must not suggest one.
        let can_ask_user = self.backend() != AgentBackend::Agy;
        if !tool_name.is_empty()
            && let Some(hint) = self
                .refusals
                .record(&tool_name, &text, is_error, can_ask_user)
        {
            // The agent is the one looping, so the hint goes to it straight away (every
            // backend accepts a message mid-turn); the researcher sees that it was sent.
            self.send_automatic(
                &hint,
                &format!("Loop detected. Assay told the agent: {hint}"),
            );
        }
        if tool_name == COMPLETE_TOOL && !is_error {
            // The substep moved on, so Assay's nudges start counting again.
            self.nudges = 0;
        }
        tool_name == COMPLETE_TOOL || tool_name == BLOCKED_TOOL || tool_name == PROPOSE_TOOL
    }

    /// A model switch mid-session (Codex, AGY) takes effect on the next turn: a turn that
    /// ends cleanly confirms it, an error means the backend refused it.
    fn confirm_requested_model(&mut self, is_error: bool, text: &str) {
        let Some(requested) = self.requested_model.take() else {
            return;
        };
        if is_error {
            self.notice(
                &format!(
                    "{} did not switch to {requested}: {text}",
                    self.backend().label()
                ),
                true,
            );
            return;
        }
        if requested.is_empty() {
            self.notice("Now on the default model.", false);
            self.running_model = None;
            return;
        }
        self.notice(&format!("Now on model {requested}."), false);
        self.running_model = Some(requested);
    }

    fn record_file(&mut self, path: &Path, root: &Path, trace_path: &Path, step: &str) {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string();
        match rlab_core::util::hash::file_sha256(path) {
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
        // Completing a step is checked by Assay itself, and blocking only stops work, so
        // neither needs the researcher's approval.
        if (request.tool_name == COMPLETE_TOOL
            || request.tool_name == BLOCKED_TOOL
            || request.tool_name == PROPOSE_TOOL)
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

    /// Rebuild the visible chat items from a card's (or lead's) trace. Returns empty when
    /// the trace has no conversation events yet (e.g. only an initial `StepEntered`).
    pub fn replay_items(trace: &[TraceEvent]) -> Vec<ChatItem> {
        let has_conversation = trace.iter().any(|event| {
            matches!(
                event.kind,
                TraceKind::Message { .. } | TraceKind::ToolCall { .. } | TraceKind::Question { .. }
            )
        });
        if !has_conversation {
            return Vec::new();
        }
        let mut history = Vec::new();
        for event in trace {
            let item = match &event.kind {
                TraceKind::Message {
                    role,
                    summary,
                    text,
                    ..
                } => {
                    let body = text.as_ref().unwrap_or(summary).clone();
                    match role {
                        Role::User => ChatItem::User(body),
                        Role::Agent => ChatItem::Agent(body),
                        Role::Checker => ChatItem::Notice {
                            text: body,
                            error: false,
                        },
                    }
                }
                TraceKind::ToolCall {
                    id, tool, summary, ..
                } => match id {
                    Some(id) if !id.is_empty() => ChatItem::Tool {
                        id: id.clone(),
                        name: tool.clone(),
                        summary: summary.clone(),
                        input: None,
                        result: None,
                        nested: false,
                    },
                    _ => ChatItem::RecordedTool {
                        name: tool.clone(),
                        summary: summary.clone(),
                    },
                },
                TraceKind::ToolResult {
                    tool_use_id,
                    output,
                    is_error,
                } => {
                    for prev in history.iter_mut().rev() {
                        if let ChatItem::Tool { id, result, .. } = prev
                            && id == tool_use_id
                        {
                            *result = Some((output.clone(), *is_error));
                            break;
                        }
                    }
                    continue;
                }
                TraceKind::Question { text, answer } => ChatItem::Question {
                    text: text.clone(),
                    answer: answer.clone().unwrap_or_default(),
                },
                // Step changes are left out: a live session shows none either, and the
                // trace names steps only by their playbook ids.
                _ => continue,
            };
            history.push(item);
        }
        // Any replayed tool call without a recorded outcome is historical, not still running.
        for item in &mut history {
            if let ChatItem::Tool {
                name,
                summary,
                result: None,
                ..
            } = item
            {
                *item = ChatItem::RecordedTool {
                    name: std::mem::take(name),
                    summary: std::mem::take(summary),
                };
            }
        }
        history
    }

    /// Rebuild the visible chat from the card's trace, for a resumed session.
    pub fn replay(&mut self, trace: &[TraceEvent]) {
        let mut history = Self::replay_items(trace);
        if history.is_empty() {
            return;
        }
        history.push(ChatItem::Notice {
            text: "Earlier conversation, restored from the project trace.".to_string(),
            error: false,
        });
        history.append(&mut self.chat);
        self.chat = history;
    }

    /// Claude started the conversation: save its id so later starts resume it.
    fn confirm_claude_session(&mut self, session_id: &str) {
        self.config.session_id = session_id.to_string();
        self.config.resume = true;
        let saved = registry::save_claude_session(&self.config.project, &self.card_id, session_id);
        if let Err(err) = saved {
            self.notice(
                &format!("Could not save the Claude session id: {err}"),
                true,
            );
        }
    }

    /// Claude has no conversation under the saved id: an earlier start ended before
    /// Claude wrote anything, so there is nothing to lose. Forget the id and ask for a
    /// fresh start. Returns whether that was the case.
    fn missing_claude_conversation(&mut self, stderr_tail: &str) -> bool {
        let missing = self.config.agent_backend == AgentBackend::Claude
            && self.config.resume
            && stderr_tail.contains(NO_CONVERSATION);
        if !missing {
            return false;
        }
        if let Err(err) = registry::forget_claude_session(&self.config.project, &self.card_id) {
            self.notice(
                &format!("Could not forget the dead Claude session id: {err}"),
                true,
            );
            return false;
        }
        self.config.resume = false;
        self.config.session_id = registry::new_claude_session_id();
        self.fresh_start = true;
        self.notice(
            "Claude had no saved conversation for this agent: its first start ended before \
             Claude saved anything. Starting it again in a new conversation; its trace and \
             files are kept.",
            false,
        );
        true
    }

    /// Credit to this agent the files git sees changed since its shell command started:
    /// `cat > file`, a script's output or `uv add` never reach Assay as tool results.
    fn record_shell_changes(
        &mut self,
        started_ms: u64,
        root: &Path,
        trace_path: &Path,
        step: &str,
    ) {
        if !rlab_core::git::is_repo(root) {
            return;
        }
        match rlab_core::git::changed_since(root, started_ms) {
            Ok(paths) => {
                for path in paths {
                    self.record_file(&root.join(path), root, trace_path, step);
                }
            }
            Err(err) => self.notice(
                &format!("Could not see which files the command changed: {err}"),
                true,
            ),
        }
    }
}

/// The tool name every backend reports shell commands under.
const SHELL_TOOL: &str = "Bash";

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}
