//! A live agent session for one card: the running `claude` process, the chat as the
//! studio shows it, and the trace events it records while the agent works.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rlab_core::agent::{
    AgentEvent, AgentSession, PermissionRequest, SessionConfig, Usage, prompt, registry,
};
use rlab_core::project::card::Card;
use rlab_core::project::plan;
use rlab_core::project::playbook::Playbook;
use rlab_core::project::trace::{self, TraceEvent, TraceKind};
use rlab_core::types::{AgentBackend, PermissionMode, SkillRole};
use serde_json::Value;

mod choice;
mod events;
mod session_control;
mod start;

pub use choice::{
    AgentBinaries, SessionChoice, SwitchReason, handoff_message, handoff_message_with_trace,
};
pub use session_control::Deferred;
use start::{Start, start_notices};

pub const ASK_TOOL: &str = rlab_core::agent::session::ASK_USER_TOOL;
pub const COMPLETE_TOOL: &str = "mcp__rlab__complete_step";
pub const BLOCKED_TOOL: &str = "mcp__rlab__report_blocked";
pub const PROPOSE_TOOL: &str = "mcp__rlab__propose_flow";

/// Include local file references in a user prompt so the agent can
/// inspect attachments with its existing read tools. URLs remain normal prompt text.
pub fn prompt_with_attachments(text: &str, paths: &[PathBuf]) -> String {
    let mut prompt = text.trim().to_string();
    if paths.is_empty() {
        return prompt;
    }
    if prompt.is_empty() {
        prompt.push_str("Please inspect the attached files.");
    }
    prompt.push_str("\n\nAttached local files:\n");
    for path in paths {
        prompt.push_str("- ");
        prompt.push_str(&path.display().to_string());
        prompt.push('\n');
    }
    prompt
}

#[derive(Debug, Clone)]
pub enum ChatItem {
    User(String),
    Agent(String),
    Tool {
        id: String,
        name: String,
        summary: String,
        /// Full input shown when the researcher expands the tool row.
        input: Option<String>,
        result: Option<(String, bool)>,
        /// Made by a subagent rather than the card's agent.
        nested: bool,
    },
    /// A tool call restored from the trace, which keeps no outcome: shown neither as
    /// succeeded nor as failed.
    RecordedTool {
        name: String,
        summary: String,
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
    /// Pending requests whose turn ended before the researcher answered. Codex cancels
    /// what is still open when a turn ends (an agent in Codex's code mode can ask and
    /// keep working), so an answer to one goes to the agent as a new message instead.
    pub left_open: std::collections::HashSet<String>,
    /// When the current turn started; `None` while the agent waits.
    pub busy_since: Option<std::time::Instant>,
    /// When the session last reported anything (a message, a tool call, a result).
    pub last_event: Option<std::time::Instant>,
    /// The model the session reported when it connected.
    pub running_model: Option<String>,
    /// A model asked for but not yet confirmed by the session ("switching…").
    pub requested_model: Option<String>,
    /// Claude had no conversation under the saved id (an earlier start ended before
    /// Claude wrote anything): start it again in a new conversation on the next pump.
    pub fresh_start: bool,
    /// Its last turn ended normally; Assay decides on the next tick whether the agent
    /// stopped before finishing its substep.
    pub turn_ended: bool,
    /// Times in a row Assay asked it to carry on without the substep moving forward.
    pub nudges: u32,
    /// When each running shell command started (Unix ms), by tool call id: files it
    /// changes are credited to this agent when it ends.
    pub(crate) shell_started: std::collections::HashMap<String, u64>,
    pub usage: Option<Usage>,
    pub limit_hit: bool,
    pub snooze_until: Option<u64>,
    /// A backend switch or restart waiting for the current turn to end.
    pub deferred: Option<Deferred>,
    /// Messages waiting for the agent to be free, oldest first, with what the chat shows.
    pub outbox: VecDeque<(String, ChatItem)>,
    pub cost_usd: f64,
    pub draft: String,
    pub answer_draft: String,
    pub(super) refusals: rlab_core::agent::harness_policy::RefusalTracker,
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
        choice: SessionChoice,
        wake: impl Fn() + Send + 'static,
    ) -> Result<LiveSession, String> {
        let planning = plan::is_planner(card);
        let role = if planning {
            SkillRole::Planner
        } else {
            SkillRole::Substeps
        };
        let (permission, prompt) = if plan::revision::is_revision_planner(card) {
            // The planner reads where every substep stands when it starts, so a restart
            // sees work that finished in the meantime.
            let workflow = plan::revision::context(root)
                .map_err(|err| format!("Cannot read the workflow the change is for: {err}"))?;
            (
                PermissionMode::Plan,
                prompt::render_revision(card, &workflow),
            )
        } else if planning {
            (PermissionMode::Plan, prompt::render_planning(card))
        } else {
            (choice.permission_mode, prompt::render(card, playbook))
        };
        let start = Start {
            agent_id: &card.meta.id,
            role,
            permission_mode: permission,
            system_prompt: prompt,
        };
        Self::start_session(root, start, choice, wake)
    }

    /// Start the project lead's session.
    pub fn start_lead(
        root: &Path,
        choice: SessionChoice,
        wake: impl Fn() + Send + 'static,
    ) -> Result<LiveSession, String> {
        let start = Start {
            agent_id: rlab_core::agent::LEAD_ID,
            role: SkillRole::Lead,
            permission_mode: choice.permission_mode,
            system_prompt: prompt::render_lead(),
        };
        Self::start_session(root, start, choice, wake)
    }

    fn start_session(
        root: &Path,
        start: Start,
        choice: SessionChoice,
        wake: impl Fn() + Send + 'static,
    ) -> Result<LiveSession, String> {
        let Start {
            agent_id,
            role,
            permission_mode,
            system_prompt,
        } = start;
        let skills = rlab_core::skills::prepare(root, role, &choice.binaries.skill_homes)
            .map_err(|err| format!("Cannot give the agent its skills: {err}"))?;
        let (session_id, codex_thread_id, agy_session_id, resume) = match choice.agent_backend {
            AgentBackend::Claude => {
                match registry::claude_session(root, agent_id).map_err(|err| err.to_string())? {
                    Some(id) => (id, None, None, true),
                    None => (registry::new_claude_session_id(), None, None, false),
                }
            }
            AgentBackend::Codex => {
                let thread =
                    registry::codex_thread(root, agent_id).map_err(|err| err.to_string())?;
                let existed = thread.is_some();
                (thread.clone().unwrap_or_default(), thread, None, existed)
            }
            AgentBackend::Agy => {
                let sid = registry::agy_session(root, agent_id).map_err(|err| err.to_string())?;
                let existed = sid.is_some();
                (sid.clone().unwrap_or_default(), None, sid, existed)
            }
        };
        let config = SessionConfig {
            agent_backend: choice.agent_backend,
            claude: choice.binaries.claude,
            codex: choice.binaries.codex,
            agy: choice.binaries.agy,
            codex_model: choice.codex_model,
            agy_model: choice.agy_model,
            codex_thread_id,
            agy_session_id,
            rlab: rlab_binary(),
            project: root.to_path_buf(),
            card_id: agent_id.to_string(),
            session_id,
            resume,
            model: choice.model,
            effort: choice.effort,
            permission_mode,
            backend: choice.backend,
            mcp_servers: choice.mcp_servers,
            system_prompt,
            skills,
        };
        let session = AgentSession::spawn(&config, wake)
            .map_err(|err| format!("cannot start {}: {err}", choice.agent_backend.as_str()))?;
        let label = choice.agent_backend.label();
        let note = if resume {
            format!("Resumed this card's {label} session.")
        } else {
            format!("Started a new {label} session for this card.")
        };
        let chat = start_notices(note, &config.skills);
        Ok(LiveSession {
            card_id: agent_id.to_string(),
            config,
            session: Some(session),
            chat,
            pending: VecDeque::new(),
            left_open: std::collections::HashSet::new(),
            busy_since: None,
            last_event: None,
            running_model: None,
            requested_model: None,
            fresh_start: false,
            turn_ended: false,
            nudges: 0,
            shell_started: std::collections::HashMap::new(),
            usage: None,
            limit_hit: false,
            snooze_until: None,
            deferred: None,
            outbox: VecDeque::new(),
            cost_usd: 0.0,
            draft: String::new(),
            answer_draft: String::new(),
            refusals: Default::default(),
        })
    }

    pub fn send(&mut self, text: &str) {
        self.send_with_note(text, "");
    }

    /// Send the researcher's `text` plus a `note` for the agent only; the chat shows
    /// just what the researcher wrote.
    pub fn send_with_note(&mut self, text: &str, note: &str) {
        let message = if note.is_empty() {
            text.to_string()
        } else {
            format!("{text}\n\n{note}")
        };
        // The researcher stepped in, so Assay's own nudges start counting again.
        self.nudges = 0;
        self.deliver(&message, ChatItem::User(text.to_string()));
    }

    /// Send a message Assay wrote on its own (e.g. the kickoff); the chat shows `shown`
    /// as a notice, not as the researcher's words.
    pub fn send_automatic(&mut self, message: &str, shown: &str) {
        self.deliver(
            message,
            ChatItem::Notice {
                text: shown.to_string(),
                error: false,
            },
        );
    }

    fn deliver(&mut self, message: &str, shown: ChatItem) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        match session.send_user(message) {
            Ok(()) => {
                if let ChatItem::User(ref text) = shown {
                    let visible = crate::workspace::messaging::shown_text(text);
                    let trace_path = rlab_core::project::layout::traces_dir(&self.config.project)
                        .join(format!("{}.jsonl", self.card_id));
                    let step = if self.card_id == crate::agents::LEAD_ID {
                        crate::agents::LEAD_ID.to_string()
                    } else {
                        rlab_core::project::Project::load(&self.config.project)
                            .ok()
                            .and_then(|project| {
                                project
                                    .card(&self.card_id)
                                    .map(|card| card.meta.step.clone())
                            })
                            .unwrap_or_else(|| "work".to_string())
                    };
                    let _ = rlab_core::project::trace::append(
                        &trace_path,
                        &rlab_core::project::trace::TraceEvent::now(
                            &self.card_id,
                            &step,
                            rlab_core::project::trace::TraceKind::Message {
                                session: self.config.session_id.clone(),
                                uuid: String::new(),
                                role: rlab_core::project::trace::Role::User,
                                summary: crate::agents::summaries::first_line(visible, 100),
                                text: Some(visible.to_string()),
                            },
                        ),
                    );
                }
                self.chat.push(shown);
                self.busy_since.get_or_insert_with(std::time::Instant::now);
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
    /// The turn ended: whatever the agent still waits on is no longer awaited by it.
    pub fn leave_pending_open(&mut self) {
        let ids: Vec<String> = self
            .pending
            .iter()
            .map(|request| request.request_id.clone())
            .collect();
        self.left_open.extend(ids);
    }

    pub fn resolve(&mut self, allow: bool, answer: Option<String>, trace_path: &Path, step: &str) {
        let Some(request) = self.pending.pop_front() else {
            return;
        };
        if self.left_open.remove(&request.request_id) {
            self.answer_draft.clear();
            self.resolve_late(&request, allow, answer, trace_path, step);
            return;
        }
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
            self.record_answer(&request, answer, trace_path, step);
        }
    }

    /// Answer a request whose turn already ended: a question's answer is kept and sent to
    /// the agent as a new message; anything else no longer has anyone to act on it.
    fn resolve_late(
        &mut self,
        request: &PermissionRequest,
        allow: bool,
        answer: Option<String>,
        trace_path: &Path,
        step: &str,
    ) {
        let Some(answer) = answer.filter(|_| allow) else {
            self.notice(
                "The agent's turn had ended before this was answered, so nothing was sent.",
                false,
            );
            return;
        };
        let text = self.record_answer(request, answer.clone(), trace_path, step);
        let message = format!(
            "Your question to the researcher, “{text}”, was answered after your turn ended. The researcher answered: {answer}\n\nCarry on with that."
        );
        self.send_when_free(
            message,
            ChatItem::Notice {
                text: "The agent's turn had ended before you answered, so Assay sent the answer as a new message.".to_string(),
                error: false,
            },
        );
    }

    /// Keep a question's answer in the chat, the decision log and the trace; returns
    /// the question.
    fn record_answer(
        &mut self,
        request: &PermissionRequest,
        answer: String,
        trace_path: &Path,
        step: &str,
    ) -> String {
        let text = request.input["question"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        self.chat.push(ChatItem::Question {
            text: text.clone(),
            answer: answer.clone(),
        });
        let logged = rlab_core::project::decisions::by_researcher(
            &self.config.project,
            Some(&self.card_id),
            &format!("Answered “{text}”: {answer}"),
        );
        if let Err(err) = logged {
            self.notice(&format!("Could not write the decision log: {err}"), true);
        }
        let event = TraceKind::Question {
            text: text.clone(),
            answer: Some(answer),
        };
        self.record(trace_path, step, event);
        text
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachments_and_links_are_included_in_the_message_sent_to_the_agent() {
        let paths = vec![
            PathBuf::from("/tmp/chart.png"),
            PathBuf::from("/tmp/notes.txt"),
        ];
        let prompt = prompt_with_attachments("Compare this with https://example.com/paper", &paths);

        assert!(prompt.contains("Compare this with https://example.com/paper"));
        assert!(prompt.contains("/tmp/chart.png"));
        assert!(prompt.contains("/tmp/notes.txt"));
    }

    #[test]
    fn attachment_only_messages_get_a_useful_instruction() {
        let prompt = prompt_with_attachments("", &[PathBuf::from("/tmp/image.png")]);
        assert!(prompt.starts_with("Please inspect the attached files."));
        assert!(prompt.contains("/tmp/image.png"));
    }
}
