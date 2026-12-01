//! How a substep and an agent stand, in the terms the board and the graph show.

use rlab_app::agents::state::AgentState;
use rlab_app::graph::SubstepStatus;
use rlab_core::project::flow::NodeState;
use rlab_core::types::{AgentBackend, StepKind};
use serde::Serialize;

/// Where a workflow substep stands. A substep's card keeps the status `plan` while its
/// agent works, so this, never the card status, is what the board shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum SubstepState {
    Waiting,
    Ready,
    Queued,
    Working,
    NeedsYou,
    Paused,
    Checking,
    Done,
    /// A workflow revision changed work it builds on; it reruns after that passes.
    OutOfDate,
    Blocked,
    Abandoned,
}

impl From<SubstepStatus> for SubstepState {
    fn from(status: SubstepStatus) -> Self {
        match status {
            SubstepStatus::Waiting => SubstepState::Waiting,
            SubstepStatus::Ready => SubstepState::Ready,
            SubstepStatus::Queued => SubstepState::Queued,
            SubstepStatus::Working => SubstepState::Working,
            SubstepStatus::NeedsYou => SubstepState::NeedsYou,
            SubstepStatus::Paused => SubstepState::Paused,
            SubstepStatus::RunGoing | SubstepStatus::PlanReview => SubstepState::Working,
            SubstepStatus::Checking => SubstepState::Checking,
            SubstepStatus::Done => SubstepState::Done,
            SubstepStatus::OutOfDate => SubstepState::OutOfDate,
            SubstepStatus::Blocked => SubstepState::Blocked,
            SubstepStatus::Abandoned => SubstepState::Abandoned,
        }
    }
}

/// The board's filter: which substeps the researcher is looking for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum StatusGroup {
    /// Waits on the researcher: a question, a paused turn, or a blocked step.
    Attention,
    /// An agent or the checker is on it, or it waits for a session slot.
    Active,
    /// Not started yet.
    Upcoming,
    Finished,
}

pub fn group_of(status: SubstepStatus) -> StatusGroup {
    match status {
        SubstepStatus::NeedsYou | SubstepStatus::Paused | SubstepStatus::Blocked => {
            StatusGroup::Attention
        }
        SubstepStatus::Working
        | SubstepStatus::RunGoing
        | SubstepStatus::PlanReview
        | SubstepStatus::Checking
        | SubstepStatus::Queued => StatusGroup::Active,
        SubstepStatus::Ready | SubstepStatus::Waiting | SubstepStatus::OutOfDate => {
            StatusGroup::Upcoming
        }
        SubstepStatus::Done | SubstepStatus::Abandoned => StatusGroup::Finished,
    }
}

/// The small live marker on a card that is not a workflow substep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum AgentMarker {
    None,
    Working,
    Queued,
    NeedsYou,
    LimitReached,
    /// The session is open and waits for the researcher's next message.
    Idle,
}

pub fn marker_of(state: &AgentState) -> AgentMarker {
    match state {
        AgentState::Working { .. } => AgentMarker::Working,
        AgentState::Queued => AgentMarker::Queued,
        AgentState::NeedsYou => AgentMarker::NeedsYou,
        AgentState::LimitReached => AgentMarker::LimitReached,
        AgentState::Idle => AgentMarker::Idle,
        AgentState::NotStarted | AgentState::Snoozed { .. } | AgentState::Stopped => {
            AgentMarker::None
        }
    }
}

/// What a working agent is doing right now, for the line under its row.
pub fn activity_of(state: &AgentState) -> Option<String> {
    match state {
        AgentState::Working { activity, .. } if !activity.trim().is_empty() => {
            Some(activity.clone())
        }
        _ => None,
    }
}

/// Compact token usage summary for a substep or playbook step.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TokenView {
    /// Short count like "142k" or "2.4M".
    pub label: String,
    /// Full breakdown like "136k in · 2.2M cached · 21k out".
    pub detail: String,
    pub total: f64,
}

pub fn token_view(usage: rlab_core::agent::TokenUsage) -> Option<TokenView> {
    if usage.is_empty() {
        return None;
    }
    Some(TokenView {
        label: rlab_core::agent::tokens::format_compact(usage.total()),
        detail: rlab_core::agent::tokens::format_breakdown(usage),
        total: usage.total() as f64,
    })
}

/// The backend to name next to a substep, only when it is not the project's default.
pub fn backend_badge(on: AgentBackend, project_default: AgentBackend) -> Option<String> {
    (on != project_default).then(|| on.label().to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum PlaybookStepKind {
    Work,
    Ask,
    Run,
    Gate,
    Check,
}

impl From<StepKind> for PlaybookStepKind {
    fn from(kind: StepKind) -> Self {
        match kind {
            StepKind::Work => PlaybookStepKind::Work,
            StepKind::Ask => PlaybookStepKind::Ask,
            StepKind::Run => PlaybookStepKind::Run,
            StepKind::Gate => PlaybookStepKind::Gate,
            StepKind::Check => PlaybookStepKind::Check,
        }
    }
}

/// A playbook step's state in words.
pub fn step_label(state: NodeState) -> &'static str {
    match state {
        NodeState::Pending => "Not started",
        NodeState::Active => "Current step",
        NodeState::Done => "Done",
        NodeState::Failed => "Failed",
        NodeState::NeedsYou => "Needs you",
        NodeState::Stale => "Out of date",
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn substeps_waiting_on_the_researcher_are_grouped_for_attention() {
        assert_eq!(group_of(SubstepStatus::Paused), StatusGroup::Attention);
        assert_eq!(group_of(SubstepStatus::Blocked), StatusGroup::Attention);
        assert_eq!(group_of(SubstepStatus::Queued), StatusGroup::Active);
        assert_eq!(group_of(SubstepStatus::Waiting), StatusGroup::Upcoming);
        assert_eq!(group_of(SubstepStatus::Abandoned), StatusGroup::Finished);
    }

    #[test]
    fn a_working_agent_shows_what_it_is_doing() {
        let working = AgentState::Working {
            activity: "Reading train.py".into(),
            since: Instant::now(),
        };
        assert_eq!(marker_of(&working), AgentMarker::Working);
        assert_eq!(activity_of(&working).as_deref(), Some("Reading train.py"));
        assert_eq!(activity_of(&AgentState::Idle), None);
        assert_eq!(marker_of(&AgentState::Stopped), AgentMarker::None);
    }

    #[test]
    fn the_backend_is_named_only_when_it_differs_from_the_default() {
        assert_eq!(
            backend_badge(AgentBackend::Codex, AgentBackend::Claude).as_deref(),
            Some("Codex")
        );
        assert_eq!(
            backend_badge(AgentBackend::Claude, AgentBackend::Claude),
            None
        );
    }

    #[test]
    fn step_states_read_as_words() {
        assert_eq!(step_label(NodeState::Active), "Current step");
        assert_eq!(step_label(NodeState::Stale), "Out of date");
    }
}
