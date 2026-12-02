//! The selected substep's feed under the workflow graph: which backend it runs on, its
//! status card and controls, the check controls, its recent activity, and the request
//! its agent waits on.

use std::path::PathBuf;

use hlab_app::agents::FirstPrompt;
use hlab_app::agents::backends::Fallback;
use hlab_app::agents::live::LiveSession;
use hlab_app::agents::state::AgentState;
use hlab_app::workspace::Workspace;
use hlab_app::workspace::substep_status::{SubstepStatus, Toggle};
use hlab_core::types::{AgentBackend, Status};
use serde::Serialize;

use super::chat_items::{
    AgentBackendOption, Backend, ChatEntry, PendingRequest, backend_option, chat_entries,
    pending_request,
};
use super::limit_banner::{LimitView, limit_view};
use super::saved_chat::SavedChat;
use super::status_card::{StatusCard, substep_card};

/// Most recent activity items shown unless the researcher asks for all of them.
const FEED_ITEMS: usize = 40;

#[derive(Debug, Clone, Copy, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ToggleView {
    Cancel,
    Stop,
    Start,
}

impl From<Toggle> for ToggleView {
    fn from(toggle: Toggle) -> Self {
        match toggle {
            Toggle::Cancel => ToggleView::Cancel,
            Toggle::Stop => ToggleView::Stop,
            Toggle::Start => ToggleView::Start,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SubstepRunsOn {
    pub current: Backend,
    pub options: Vec<AgentBackendOption>,
    /// "Switches to Codex when this turn ends", while a switch waits.
    pub pending: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckControls {
    /// Why the checker could not run, when it could not.
    pub error: Option<String>,
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SubstepFeed {
    pub card_id: String,
    pub title: String,
    pub runs_on: SubstepRunsOn,
    pub status: StatusCard,
    pub can_continue: bool,
    pub can_interrupt: bool,
    pub toggle: Option<ToggleView>,
    pub can_reopen: bool,
    pub limit: Option<LimitView>,
    pub check: Option<CheckControls>,
    pub has_session: bool,
    pub entries: Vec<ChatEntry>,
    /// Earlier items left out of `entries`.
    pub earlier: u32,
    /// Why its saved conversation could not be shown.
    pub history_error: Option<String>,
    /// What the feed says while there is no conversation yet.
    pub empty_hint: String,
    /// The researcher's message that goes out when its agent starts.
    pub waiting_first_prompt: Option<String>,
    pub pending: Option<PendingRequest>,
    pub more_pending: u32,
    /// What a note does on a done or checked substep.
    pub composer_hint: Option<String>,
}

/// A feed built on the workspace thread, still missing what is read from files: its
/// saved conversation and the project's backend setting.
pub struct FeedDraft {
    pub feed: SubstepFeed,
    /// Set while no session is live.
    saved: Option<SavedChat>,
    /// Set while it is not running, when its next start's backend comes from the settings.
    configured: Option<ConfiguredBackend>,
}

/// The backend a card's next start uses: its setting, moved by a usage-limit fallback.
struct ConfiguredBackend {
    root: PathBuf,
    task: String,
    fallback: Option<Fallback>,
}

impl ConfiguredBackend {
    fn resolve(&self) -> AgentBackend {
        let configured = hlab_core::project::settings::load(&self.root)
            .map_or(AgentBackend::default(), |settings| {
                settings.backend_for(&self.task)
            });
        self.fallback
            .map_or(configured, |fallback| fallback.apply(configured))
    }
}

impl FeedDraft {
    /// Read what the workspace thread left out. Slow for a long trace: call it off the
    /// workspace thread.
    pub fn finish(mut self) -> SubstepFeed {
        if let Some(saved) = &self.saved {
            let shown = saved.load();
            self.feed.entries = shown.entries;
            self.feed.earlier = shown.earlier;
            self.feed.history_error = shown.error;
        }
        if let Some(configured) = &self.configured {
            self.feed.runs_on.current = configured.resolve().into();
        }
        self.feed
    }
}

pub fn substep_feed(workspace: &Workspace, task: &str, all: bool) -> Result<FeedDraft, String> {
    let gone = || "This card is no longer in the project.".to_string();
    let project = workspace.project.as_ref().ok_or_else(gone)?;
    let card = project.card(task).ok_or_else(gone)?;
    let status = card.meta.status;
    let live = workspace.agents.live.get(task);
    let running = workspace.agent_running(task);
    let state = workspace.agents.state(task);
    let limit = (!all).then_some(FEED_ITEMS);
    let (entries, earlier) = chat_entries(live, limit);
    let saved = live.is_none().then(|| SavedChat {
        path: project.trace_path(task),
        limit,
    });
    let (runs_on, configured) = runs_on(workspace, task);
    let (pending, more_pending) = pending_request(live);
    let substep_status = workspace.substep_status(task);
    let feed = SubstepFeed {
        card_id: task.to_string(),
        title: card.meta.title.clone(),
        runs_on,
        status: substep_card(&substep_status),
        // Waking an agent that waits on its runs only makes it look and go idle again.
        can_continue: state == AgentState::Idle
            && !matches!(
                substep_status,
                SubstepStatus::WaitingForRuns(_)
                    | SubstepStatus::WaitingForPlanReview
                    | SubstepStatus::WaitingOnPrerequisites
            ),
        can_interrupt: running && live.is_some_and(|live| live.busy_since.is_some()),
        toggle: workspace.substep_toggle(task).map(ToggleView::from),
        can_reopen: workspace.can_reopen(task),
        limit: live.and_then(|live| limit_view(live, &workspace.agents)),
        check: (status == Status::Check).then(|| CheckControls {
            error: workspace.checks.last_error.get(task).cloned(),
            running: workspace.checks.is_running(task),
        }),
        has_session: live.is_some(),
        entries,
        earlier,
        history_error: None,
        empty_hint: empty_hint(status).to_string(),
        waiting_first_prompt: waiting_first_prompt(workspace, task, running),
        pending,
        more_pending,
        composer_hint: composer_hint(status),
    };
    Ok(FeedDraft {
        feed,
        saved,
        configured,
    })
}

/// The backend it runs on now. While it is not running, the one its next start uses is
/// left to read from the settings.
fn runs_on(workspace: &Workspace, task: &str) -> (SubstepRunsOn, Option<ConfiguredBackend>) {
    let live = workspace.agents.live.get(task);
    let running = live.filter(|live| live.running()).map(LiveSession::backend);
    let configured = running.is_none().then(|| ConfiguredBackend {
        root: workspace.root.clone(),
        task: task.to_string(),
        fallback: workspace.agents.active_fallback(),
    });
    let runs_on = SubstepRunsOn {
        current: running.unwrap_or_default().into(),
        options: AgentBackend::ALL.into_iter().map(backend_option).collect(),
        pending: live
            .and_then(|live| live.deferred.as_ref())
            .map(|deferred| deferred.describe()),
    };
    (runs_on, configured)
}

/// A note starts a waiting agent with the researcher's instructions; on a done or checked
/// substep it only asks about the work.
fn empty_hint(status: Status) -> &'static str {
    match status {
        Status::Done | Status::Check => {
            "No conversation was recorded. You can still ask its agent about the work below."
        }
        _ => {
            "What its agent reads, runs and says shows up here. Send it a note below to start \
             it with your instructions."
        }
    }
}

/// A message for an agent that has not started yet waits; say so, or it looks lost.
fn waiting_first_prompt(workspace: &Workspace, task: &str, running: bool) -> Option<String> {
    if running {
        return None;
    }
    match workspace.agents.first_prompts.get(task)? {
        FirstPrompt::Researcher(text) => Some(text.lines().next().unwrap_or_default().to_string()),
        FirstPrompt::Automatic { .. } => None,
    }
}

fn composer_hint(status: Status) -> Option<String> {
    let hint = match status {
        Status::Done => "It answers without changing its files. To change the work, reopen it.",
        Status::Check => "It answers without changing its files while it is being checked.",
        _ => return None,
    };
    Some(hint.to_string())
}

#[cfg(test)]
mod tests {
    use hlab_app::agents::AgentCommand;
    use hlab_app::agents::live::ChatItem;
    use hlab_core::project::trace::{Role, TraceEvent, TraceKind};

    use super::super::fixture::Fixture;
    use super::super::status_card::StatusKind;
    use super::*;

    #[test]
    fn a_card_that_is_gone_says_so() {
        let fx = Fixture::new(&[]);
        assert!(substep_feed(&fx.workspace, "e9", false).is_err());
    }

    #[test]
    fn a_done_substep_offers_reopening_and_no_start() {
        let fx = Fixture::new(&[("e1", "done")]);
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap().finish();
        assert_eq!(feed.status.kind, StatusKind::Done);
        assert!(feed.can_reopen);
        assert!(feed.toggle.is_none());
        assert!(feed.composer_hint.is_some());
        assert!(!feed.has_session);
    }

    #[test]
    fn a_substep_with_the_checker_shows_its_check_controls() {
        let mut fx = Fixture::new(&[("e1", "check")]);
        fx.workspace
            .checks
            .last_error
            .insert("e1".into(), "out of usage".into());
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap().finish();
        let check = feed.check.unwrap();
        assert_eq!(check.error.as_deref(), Some("out of usage"));
        assert!(!check.running);
        assert_eq!(feed.status.kind, StatusKind::WaitingForCheck);
    }

    #[test]
    fn a_running_agent_can_be_stopped_and_shows_only_its_latest_items() {
        let mut fx = Fixture::new(&[("e1", "implement")]);
        fx.workspace.command("e1", AgentCommand::Start);
        let live = fx.workspace.agents.live.get_mut("e1").unwrap();
        live.busy_since = None;
        for n in 0..50 {
            live.chat.push(ChatItem::Agent(format!("line {n}")));
        }
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap().finish();
        assert!(matches!(feed.toggle, Some(ToggleView::Stop)));
        assert!(feed.can_continue);
        assert_eq!(feed.entries.len(), 40);
        assert!(feed.earlier > 0);
        let all = substep_feed(&fx.workspace, "e1", true).unwrap().finish();
        assert_eq!(all.earlier, 0);
    }

    #[test]
    fn without_a_session_its_saved_conversation_is_read_after_the_workspace_thread() {
        let fx = Fixture::new(&[("e1", "implement")]);
        let trace_path = fx.workspace.project.as_ref().unwrap().trace_path("e1");
        let event = TraceEvent::now(
            "e1",
            "work",
            TraceKind::Message {
                session: "s1".into(),
                uuid: String::new(),
                role: Role::Agent,
                summary: "Trained the probe".into(),
                text: None,
            },
        );
        hlab_core::project::trace::append(&trace_path, &event).unwrap();
        let draft = substep_feed(&fx.workspace, "e1", false).unwrap();
        assert!(draft.feed.entries.is_empty());
        let feed = draft.finish();
        assert!(matches!(
            feed.entries.as_slice(),
            [ChatEntry::Agent { text }] if text == "Trained the probe"
        ));
        assert_eq!(feed.history_error, None);
    }

    #[test]
    fn a_saved_conversation_that_cannot_be_read_says_so() {
        let fx = Fixture::new(&[("e1", "implement")]);
        let trace_path = fx.workspace.project.as_ref().unwrap().trace_path("e1");
        std::fs::create_dir_all(trace_path.parent().unwrap()).unwrap();
        std::fs::write(&trace_path, "{broken\n").unwrap();
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap().finish();
        assert!(feed.history_error.is_some());
    }

    #[test]
    fn a_substep_that_is_not_running_shows_the_backend_its_setting_names() {
        let fx = Fixture::new(&[("e1", "implement")]);
        let config = fx.workspace.root.join(".hlab/hlab.toml");
        std::fs::write(
            &config,
            "[agents]\nmax_sessions = 4\n[agents.substeps]\ne1 = \"codex\"\n",
        )
        .unwrap();
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap().finish();
        assert!(matches!(feed.runs_on.current, Backend::Codex));
    }

    #[test]
    fn an_empty_feed_invites_a_start_only_while_there_is_work_to_start() {
        let fx = Fixture::new(&[("e1", "implement"), ("e2", "done"), ("e3", "check")]);
        let hint = |task: &str| {
            substep_feed(&fx.workspace, task, false)
                .unwrap()
                .finish()
                .empty_hint
        };
        assert!(hint("e1").contains("start it with your instructions"));
        assert!(!hint("e2").contains("start it"));
        assert!(!hint("e3").contains("start it"));
    }

    #[test]
    fn a_queued_substep_can_be_cancelled_and_its_waiting_message_is_shown() {
        let mut fx = Fixture::new(&[("e1", "implement")]);
        fx.workspace.agents.queue.push_back("e1".into());
        fx.workspace.agents.first_prompts.insert(
            "e1".into(),
            FirstPrompt::Researcher("Try a smaller batch\nand more".into()),
        );
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap().finish();
        assert!(matches!(feed.toggle, Some(ToggleView::Cancel)));
        assert_eq!(feed.status.kind, StatusKind::Queued);
        assert_eq!(
            feed.waiting_first_prompt.as_deref(),
            Some("Try a smaller batch")
        );
    }
}
