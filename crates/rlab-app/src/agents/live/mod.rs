//! A live agent session for one card: the running `claude` process, the chat as the
//! studio shows it, and the trace events it records while the agent works.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rlab_core::agent::{
    AgentEvent, AgentSession, PermissionRequest, SessionConfig, Usage, prompt, registry,
};
use rlab_core::project::card::Card;
use rlab_core::project::plan;
use rlab_core::project::playbook::Playbook;
use rlab_core::project::trace::{self, TraceEvent, TraceKind};
use rlab_core::types::{AgentBackend, Billing, Effort, Model, PermissionMode};
use serde_json::Value;

pub const ASK_TOOL: &str = rlab_core::agent::session::ASK_USER_TOOL;
pub const COMPLETE_TOOL: &str = "mcp__rlab__complete_step";
pub const BLOCKED_TOOL: &str = "mcp__rlab__report_blocked";
pub const PROPOSE_TOOL: &str = "mcp__rlab__propose_flow";
const RESUME_MESSAGE: &str = "The usage limit has reset. Continue where you left off.";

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

pub enum ChatItem {
    User(String),
    Agent(String),
    Tool {
        id: String,
        name: String,
        summary: String,
        result: Option<(String, bool)>,
        /// Made by a subagent rather than the card's agent.
        nested: bool,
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
    /// When the current turn started; `None` while the agent waits.
    pub busy_since: Option<std::time::Instant>,
    /// The model the session reported when it connected.
    pub running_model: Option<String>,
    pub usage: Option<Usage>,
    pub limit_hit: bool,
    /// The researcher closed the limit dialog; the top bar still shows the limit.
    pub limit_dismissed: bool,
    pub snooze_until: Option<u64>,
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

/// How a new session runs: backend, model, effort, permissions and billing.
pub struct SessionChoice {
    pub agent_backend: AgentBackend,
    pub codex_model: Option<String>,
    pub agy_model: Option<String>,
    pub model: Model,
    pub effort: Effort,
    pub permission_mode: PermissionMode,
    pub backend: Billing,
    pub mcp_servers: BTreeMap<String, Value>,
}

impl SessionChoice {
    /// From the project's shared `[agents]` settings, the personal API key command, the
    /// target card/substep id, and a model chosen in the panel, if any.
    pub fn from_settings(
        shared: &rlab_core::project::settings::AgentSettings,
        personal: &rlab_core::project::settings::AgentPrefs,
        card_id: &str,
        model_override: Option<Model>,
    ) -> SessionChoice {
        let backend = if shared.use_api_key && !personal.api_key_command.is_empty() {
            Billing::Api {
                key_command: personal.api_key_command.clone(),
            }
        } else {
            Billing::Subscription
        };
        SessionChoice {
            agent_backend: shared.backend_for(card_id),
            codex_model: shared.codex_model.clone(),
            agy_model: shared.agy_model.clone(),
            model: model_override
                .filter(|model| *model != Model::Default)
                .unwrap_or_else(|| shared.model.clone()),
            effort: shared.effort,
            permission_mode: shared.permission_mode,
            backend,
            mcp_servers: personal.mcp_servers.clone(),
        }
    }
}

/// A concise handoff prompt sent when a session switches from one agent backend to the other.
pub fn handoff_message(
    from: AgentBackend,
    card_id: &str,
    step: Option<&str>,
    limit_reached: bool,
) -> String {
    handoff_message_with_trace(from, card_id, step, limit_reached, &[])
}

pub fn handoff_message_with_trace(
    from: AgentBackend,
    card_id: &str,
    step: Option<&str>,
    limit_reached: bool,
    trace: &[TraceEvent],
) -> String {
    rlab_core::agent::harness_policy::handoff_prompt(from, card_id, step, limit_reached, trace)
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
        let (permission, prompt) = if planning {
            (PermissionMode::Plan, prompt::render_planning(card))
        } else {
            (choice.permission_mode, prompt::render(card, playbook))
        };
        Self::start_session(root, &card.meta.id, permission, prompt, choice, wake)
    }

    /// Start the project lead's session.
    pub fn start_lead(
        root: &Path,
        choice: SessionChoice,
        wake: impl Fn() + Send + 'static,
    ) -> Result<LiveSession, String> {
        let permission = choice.permission_mode;
        let id = rlab_core::agent::LEAD_ID;
        Self::start_session(root, id, permission, prompt::render_lead(), choice, wake)
    }

    fn start_session(
        root: &Path,
        agent_id: &str,
        permission_mode: PermissionMode,
        system_prompt: String,
        choice: SessionChoice,
        wake: impl Fn() + Send + 'static,
    ) -> Result<LiveSession, String> {
        let (session_id, codex_thread_id, agy_session_id, resume) = match choice.agent_backend {
            AgentBackend::Claude => {
                let (id, existed) =
                    registry::session_for(root, agent_id).map_err(|err| err.to_string())?;
                (id, None, None, existed)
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
            claude: PathBuf::from("claude"),
            codex: PathBuf::from("codex"),
            agy: PathBuf::from("agy"),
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
        };
        let session = AgentSession::spawn(&config, wake)
            .map_err(|err| format!("cannot start {}: {err}", choice.agent_backend.as_str()))?;
        let label = choice.agent_backend.label();
        let note = if resume {
            format!("Resumed this card's {label} session.")
        } else {
            format!("Started a new {label} session for this card.")
        };
        Ok(LiveSession {
            card_id: agent_id.to_string(),
            config,
            session: Some(session),
            chat: vec![ChatItem::Notice {
                text: note,
                error: false,
            }],
            pending: VecDeque::new(),
            busy_since: None,
            running_model: None,
            usage: None,
            limit_hit: false,
            limit_dismissed: false,
            snooze_until: None,
            cost_usd: 0.0,
            draft: String::new(),
            answer_draft: String::new(),
            refusals: Default::default(),
        })
    }

    pub fn backend(&self) -> AgentBackend {
        self.config.agent_backend
    }

    pub fn running(&self) -> bool {
        self.session.is_some()
    }

    /// Running, not working on a turn, and not waiting on a permission, limit or snooze.
    pub fn is_idle(&self) -> bool {
        self.running()
            && self.busy_since.is_none()
            && self.pending.is_empty()
            && !self.limit_hit
            && self.snooze_until.is_none()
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

    /// Restart the process on the same conversation, e.g. with another model or backend.
    pub fn restart(&mut self, wake: impl Fn() + Send + 'static) -> Result<(), String> {
        self.session = None;
        match self.config.agent_backend {
            AgentBackend::Claude => self.config.resume = true,
            AgentBackend::Codex => {
                self.config.codex_thread_id =
                    registry::codex_thread(&self.config.project, &self.card_id)
                        .map_err(|err| err.to_string())?;
                self.config.resume = self.config.codex_thread_id.is_some();
            }
            AgentBackend::Agy => {
                self.config.agy_session_id =
                    registry::agy_session(&self.config.project, &self.card_id)
                        .map_err(|err| err.to_string())?;
                self.config.resume = self.config.agy_session_id.is_some();
            }
        }
        self.pending.clear();
        self.busy_since = None;
        self.limit_hit = false;
        self.snooze_until = None;
        let session = AgentSession::spawn(&self.config, wake).map_err(|err| {
            format!("cannot restart {}: {err}", self.config.agent_backend.as_str())
        })?;
        self.session = Some(session);
        self.notice("Session restarted.", false);
        Ok(())
    }

    /// Switch this session to `target` (Claude or Codex), resuming that backend's own
    /// conversation if one exists and optionally delivering a handoff prompt.
    pub fn switch_backend(
        &mut self,
        target: AgentBackend,
        handoff: Option<&str>,
        wake: impl Fn() + Send + 'static,
    ) -> Result<(), String> {
        self.session = None;
        self.config.agent_backend = target;
        match target {
            AgentBackend::Claude => {
                let (id, existed) = registry::session_for(&self.config.project, &self.card_id)
                    .map_err(|err| err.to_string())?;
                self.config.session_id = id;
                self.config.resume = existed;
            }
            AgentBackend::Codex => {
                let thread = registry::codex_thread(&self.config.project, &self.card_id)
                    .map_err(|err| err.to_string())?;
                self.config.resume = thread.is_some();
                self.config.session_id = thread.clone().unwrap_or_default();
                self.config.codex_thread_id = thread;
            }
            AgentBackend::Agy => {
                let sid = registry::agy_session(&self.config.project, &self.card_id)
                    .map_err(|err| err.to_string())?;
                self.config.resume = sid.is_some();
                self.config.session_id = sid.clone().unwrap_or_default();
                self.config.agy_session_id = sid;
            }
        }
        self.pending.clear();
        self.busy_since = None;
        self.running_model = None;
        self.usage = None;
        self.limit_hit = false;
        self.limit_dismissed = false;
        self.snooze_until = None;
        let session = AgentSession::spawn(&self.config, wake)
            .map_err(|err| format!("cannot start {}: {err}", target.as_str()))?;
        self.session = Some(session);
        self.notice(&format!("Switched this session to {}.", target.label()), false);
        if let Some(message) = handoff {
            self.send_automatic(
                message,
                &format!("Handed off to {}.", target.label()),
            );
        }
        Ok(())
    }

    pub fn stop(&mut self) {
        self.session = None;
        self.busy_since = None;
        self.pending.clear();
        self.notice(
            "Session stopped. Start it again to resume the conversation.",
            false,
        );
    }

    /// Stop the process until `until` (Unix seconds); `tick` resumes it afterwards.
    pub fn snooze(&mut self, until: u64) {
        self.session = None;
        self.busy_since = None;
        self.pending.clear();
        self.snooze_until = Some(until);
        self.notice("Snoozed until the usage limit resets.", false);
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
        self.deliver(&message, ChatItem::User(text.to_string()));
    }

    /// Send a message rlab wrote on its own (e.g. the kickoff); the chat shows `shown`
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
            let logged = rlab_core::project::decisions::by_researcher(
                &self.config.project,
                Some(&self.card_id),
                &format!("Answered “{text}”: {answer}"),
            );
            if let Err(err) = logged {
                self.notice(&format!("Could not write the decision log: {err}"), true);
            }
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

mod events;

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

    #[test]
    fn session_choice_honours_project_backend_and_substep_override() {
        let mut shared = rlab_core::project::settings::AgentSettings {
            runs_on: rlab_core::types::AgentBackend::Claude,
            codex_model: Some("gpt-6.1-sol".into()),
            ..Default::default()
        };
        shared.substeps.insert(
            "e0002-train".into(),
            rlab_core::types::AgentBackend::Codex,
        );
        let personal = rlab_core::project::settings::AgentPrefs::default();

        let default_choice = SessionChoice::from_settings(&shared, &personal, "e0001-data", None);
        assert_eq!(
            default_choice.agent_backend,
            rlab_core::types::AgentBackend::Claude
        );
        let override_choice =
            SessionChoice::from_settings(&shared, &personal, "e0002-train", None);
        assert_eq!(
            override_choice.agent_backend,
            rlab_core::types::AgentBackend::Codex
        );
        assert_eq!(override_choice.codex_model.as_deref(), Some("gpt-6.1-sol"));
    }

    #[test]
    fn handoff_message_names_previous_backend_and_current_step() {
        let msg = handoff_message(
            rlab_core::types::AgentBackend::Claude,
            "e0001-data",
            Some("implement"),
            true,
        );
        assert!(msg.contains("Claude"));
        assert!(msg.contains("usage limit"));
        assert!(msg.contains("e0001-data"));
        assert!(msg.contains("implement"));
    }
}
