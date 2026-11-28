//! The selected substep's feed under the workflow graph: which backend it runs on, its
//! status card and controls, the check controls, its recent activity, and the request
//! its agent waits on.

use rlab_app::agents::FirstPrompt;
use rlab_app::agents::live::LiveSession;
use rlab_app::workspace::Workspace;
use rlab_app::workspace::substep_status::Toggle;
use rlab_core::types::{AgentBackend, Status};
use serde::Serialize;

use super::chat_items::{
    AgentBackendOption, Backend, ChatEntry, PendingRequest, backend_option, chat_entries,
    chat_entries_from_items, pending_request,
};
use super::panel::{LimitView, limit_view};
use super::status_card::{StatusCard, substep_card};
use rlab_app::agents::state::AgentState;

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
    /// The researcher's message that goes out when its agent starts.
    pub waiting_first_prompt: Option<String>,
    pub pending: Option<PendingRequest>,
    pub more_pending: u32,
    /// What a note does on a done or checked substep.
    pub composer_hint: Option<String>,
}

pub fn substep_feed(workspace: &Workspace, task: &str, all: bool) -> Result<SubstepFeed, String> {
    let card = workspace
        .project
        .as_ref()
        .and_then(|project| project.card(task))
        .ok_or_else(|| "This card is no longer in the project.".to_string())?;
    let status = card.meta.status;
    let live = workspace.agents.live.get(task);
    let running = workspace.agent_running(task);
    let state = workspace.agents.state(task);
    let limit = (!all).then_some(FEED_ITEMS);
    let (entries, earlier) = match live {
        Some(_) => chat_entries(live, limit),
        None => workspace
            .project
            .as_ref()
            .and_then(|project| project.trace(task).ok())
            .map(|trace| {
                let items = LiveSession::replay_items(&trace);
                chat_entries_from_items(&items, limit)
            })
            .unwrap_or_default(),
    };
    let (pending, more_pending) = pending_request(live);
    Ok(SubstepFeed {
        card_id: task.to_string(),
        title: card.meta.title.clone(),
        runs_on: runs_on(workspace, task),
        status: substep_card(&workspace.substep_status(task)),
        can_continue: state == AgentState::Idle,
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
        waiting_first_prompt: waiting_first_prompt(workspace, task, running),
        pending,
        more_pending,
        composer_hint: composer_hint(status),
    })
}

/// The backend it runs on now, else the one its next start uses (its setting, moved by
/// a usage-limit fallback).
fn runs_on(workspace: &Workspace, task: &str) -> SubstepRunsOn {
    let live = workspace.agents.live.get(task);
    let current = match live.filter(|live| live.running()) {
        Some(live) => live.backend(),
        None => {
            let configured = rlab_core::project::settings::load(&workspace.root)
                .map_or(AgentBackend::default(), |settings| {
                    settings.backend_for(task)
                });
            workspace.agents.backend_to_start(configured)
        }
    };
    SubstepRunsOn {
        current: current.into(),
        options: AgentBackend::ALL.into_iter().map(backend_option).collect(),
        pending: live
            .and_then(|live| live.deferred.as_ref())
            .map(|deferred| deferred.describe()),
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
    use rlab_app::agents::AgentCommand;
    use rlab_app::agents::live::ChatItem;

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
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap();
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
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap();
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
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap();
        assert!(matches!(feed.toggle, Some(ToggleView::Stop)));
        assert!(feed.can_continue);
        assert_eq!(feed.entries.len(), 40);
        assert!(feed.earlier > 0);
        let all = substep_feed(&fx.workspace, "e1", true).unwrap();
        assert_eq!(all.earlier, 0);
    }

    #[test]
    fn a_queued_substep_can_be_cancelled_and_its_waiting_message_is_shown() {
        let mut fx = Fixture::new(&[("e1", "implement")]);
        fx.workspace.agents.queue.push_back("e1".into());
        fx.workspace.agents.first_prompts.insert(
            "e1".into(),
            FirstPrompt::Researcher("Try a smaller batch\nand more".into()),
        );
        let feed = substep_feed(&fx.workspace, "e1", false).unwrap();
        assert!(matches!(feed.toggle, Some(ToggleView::Cancel)));
        assert_eq!(feed.status.kind, StatusKind::Queued);
        assert_eq!(
            feed.waiting_first_prompt.as_deref(),
            Some("Try a smaller batch")
        );
    }
}
