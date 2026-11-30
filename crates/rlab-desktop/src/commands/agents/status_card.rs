//! The status card at the top of a substep's feed and of the project chat: what the agent
//! (or the substep) is doing, in a headline and one line on what the researcher can do.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rlab_app::agents::state::AgentState;
use rlab_app::workspace::substep_status::SubstepStatus;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum StatusKind {
    NotStarted,
    Queued,
    Working,
    NeedsYou,
    LimitReached,
    Snoozed,
    Idle,
    Stopped,
    Done,
    DoneUnchecked,
    BeingChecked,
    WaitingForCheck,
    Blocked,
    NeedsDecision,
    Abandoned,
    Paused,
    WaitingForRuns,
    /// The checker is reviewing its plan before a full run.
    WaitingForPlanReview,
    /// The substeps it builds on have not all passed.
    WaitingOnPrerequisites,
    StoppedEarly,
    /// Waiting long for a session slot.
    QueuedLong,
    /// Working but silent for long.
    Quiet,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StatusCard {
    pub kind: StatusKind,
    pub headline: String,
    pub hint: String,
    /// When the current turn started (Unix seconds), while working.
    pub since: Option<f64>,
    /// When a snoozed session resumes (Unix seconds).
    pub until: Option<f64>,
    /// Something is happening right now (a spinner, not a dot).
    pub busy: bool,
}

pub fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64())
}

/// An `Instant` in the past as Unix seconds, for the screen's own clock.
pub fn unix_time_of(instant: Instant) -> f64 {
    unix_now() - instant.elapsed().as_secs_f64()
}

fn card(kind: StatusKind, headline: impl Into<String>, hint: impl Into<String>) -> StatusCard {
    let busy = matches!(
        kind,
        StatusKind::Working
            | StatusKind::Queued
            | StatusKind::BeingChecked
            | StatusKind::WaitingForRuns
            | StatusKind::WaitingForPlanReview
            | StatusKind::WaitingOnPrerequisites
    );
    StatusCard {
        kind,
        headline: headline.into(),
        hint: hint.into(),
        since: None,
        until: None,
        busy,
    }
}

/// The card for an agent's own state. `who` is "The lead", "The planner" or "Its agent".
pub fn agent_card(state: &AgentState, who: &str) -> StatusCard {
    match state {
        AgentState::Working { activity, since } => StatusCard {
            since: Some(unix_time_of(*since)),
            ..card(
                StatusKind::Working,
                activity.clone(),
                format!("{who} is working. You can add context or interrupt it."),
            )
        },
        AgentState::NeedsYou => card(
            StatusKind::NeedsYou,
            "Needs your answer",
            format!("{who} asked something only you can decide. Answer it below."),
        ),
        AgentState::LimitReached => card(
            StatusKind::LimitReached,
            "Usage limit reached",
            "Continue on another backend, or snooze until the limit resets.",
        ),
        AgentState::Snoozed { until } => StatusCard {
            until: Some(*until as f64),
            ..card(
                StatusKind::Snoozed,
                "Snoozed",
                "It resumes on its own when the usage limit resets.",
            )
        },
        AgentState::Idle => card(
            StatusKind::Idle,
            "Waiting for your message",
            format!("{who} finished its turn and waits for you."),
        ),
        AgentState::Queued => card(
            StatusKind::Queued,
            "Queued",
            "It starts when a session slot frees up.",
        ),
        AgentState::Stopped => card(
            StatusKind::Stopped,
            "Stopped",
            "Start it again to continue the same conversation.",
        ),
        AgentState::NotStarted => card(StatusKind::NotStarted, "Not started", not_started(who)),
    }
}

fn not_started(who: &str) -> &'static str {
    match who {
        "The lead" => "Ask anything about the work, or tell it what to change.",
        "The planner" => "Describe what to plan, then start planning.",
        _ => {
            "Its agent has not started yet. Start it, or it starts on its own once the \
             substeps before it pass."
        }
    }
}

/// The card for a substep, which may say more than its agent's state.
pub fn substep_card(status: &SubstepStatus) -> StatusCard {
    match status {
        SubstepStatus::Agent(state) => agent_card(state, "Its agent"),
        SubstepStatus::Done { checked: true } => card(
            StatusKind::Done,
            "Done · passed its check",
            "Its work passed the independent check. Reopen it to change the work; it will be checked again.",
        ),
        SubstepStatus::Done { checked: false } => card(
            StatusKind::DoneUnchecked,
            "Done without its check",
            "Marked done without its independent check. Reopen it to change the work.",
        ),
        SubstepStatus::BeingChecked => card(
            StatusKind::BeingChecked,
            "Being checked",
            "Its work is done. The independent checker is reviewing it.",
        ),
        SubstepStatus::WaitingForCheck => card(
            StatusKind::WaitingForCheck,
            "Waiting for its check",
            "Its work is done; the independent check has not run yet.",
        ),
        SubstepStatus::Blocked => card(
            StatusKind::Blocked,
            "Blocked",
            "Its agent reported that it cannot go on as planned. Read why below and tell it how to proceed.",
        ),
        SubstepStatus::NeedsDecision => card(
            StatusKind::NeedsDecision,
            "Needs you",
            "It is waiting for a decision from you.",
        ),
        SubstepStatus::Abandoned => card(
            StatusKind::Abandoned,
            "Abandoned",
            "This substep was dropped from the plan.",
        ),
        SubstepStatus::Paused => card(
            StatusKind::Paused,
            "Paused",
            "Its agent worked on this before and is not running now. Start it to continue the same conversation.",
        ),
        SubstepStatus::WaitingForRuns(runs) => card(
            StatusKind::WaitingForRuns,
            waiting_for_runs(runs),
            "Assay tells its agent when the run ends, and it carries on.",
        ),
        SubstepStatus::WaitingForPlanReview => card(
            StatusKind::WaitingForPlanReview,
            "Waiting for its plan review",
            "The checker is reviewing the plan before the full run starts, so problems are caught before compute is spent. Assay tells its agent the result, and it carries on.",
        ),
        SubstepStatus::WaitingOnPrerequisites => card(
            StatusKind::WaitingOnPrerequisites,
            "Waiting on the substeps it builds on",
            "Its agent paused until they pass their checks; Assay starts it again then, with their results.",
        ),
        SubstepStatus::QueuedLong { minutes } => card(
            StatusKind::QueuedLong,
            format!("Waiting {minutes} min for a session slot"),
            "Every session slot is taken by an agent that is working or waiting on its runs. It starts when one frees up; stop another substep, or raise the session limit in Settings, to start it now.",
        ),
        SubstepStatus::Quiet { minutes } => card(
            StatusKind::Quiet,
            format!("No news from its agent for {minutes} min"),
            "It may be running a long command, or it may be stuck. Look at its last step below, and interrupt it or send a note if nothing is moving.",
        ),
        SubstepStatus::StoppedEarly => card(
            StatusKind::StoppedEarly,
            "Stopped before finishing its step",
            "It ended its turn without finishing, even after Assay asked it to carry on. Read its last message and tell it what to do.",
        ),
    }
}

/// "Waiting for run r4 to finish", "Waiting for runs r4 and r5 to finish".
fn waiting_for_runs(runs: &[String]) -> String {
    match runs {
        [run] => format!("Waiting for run {run} to finish"),
        [rest @ .., last] => format!("Waiting for runs {} and {last} to finish", rest.join(", ")),
        [] => "Waiting for its runs to finish".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_working_agent_reports_when_its_turn_started() {
        let state = AgentState::Working {
            activity: "Reading train.py".to_string(),
            since: Instant::now(),
        };
        let card = agent_card(&state, "The lead");
        assert_eq!(card.kind, StatusKind::Working);
        assert_eq!(card.headline, "Reading train.py");
        assert!(card.busy);
        assert!((unix_now() - card.since.unwrap()).abs() < 5.0);
    }

    #[test]
    fn the_lead_not_started_invites_a_question() {
        let card = agent_card(&AgentState::NotStarted, "The lead");
        assert!(card.hint.starts_with("Ask anything"));
        assert!(!card.busy);
    }

    #[test]
    fn runs_are_named_in_the_headline() {
        let one = substep_card(&SubstepStatus::WaitingForRuns(vec!["r4".into()]));
        assert_eq!(one.headline, "Waiting for run r4 to finish");
        let many = substep_card(&SubstepStatus::WaitingForRuns(vec![
            "r4".into(),
            "r5".into(),
            "r6".into(),
        ]));
        assert_eq!(many.headline, "Waiting for runs r4, r5 and r6 to finish");
    }

    #[test]
    fn a_plan_review_in_progress_is_a_wait_not_a_stop() {
        let waiting = substep_card(&SubstepStatus::WaitingForPlanReview);
        assert_eq!(waiting.kind, StatusKind::WaitingForPlanReview);
        assert_eq!(waiting.headline, "Waiting for its plan review");
        assert!(waiting.busy);
    }

    #[test]
    fn a_skipped_check_reads_differently_from_a_passed_one() {
        let passed = substep_card(&SubstepStatus::Done { checked: true });
        let skipped = substep_card(&SubstepStatus::Done { checked: false });
        assert_eq!(passed.kind, StatusKind::Done);
        assert_eq!(skipped.kind, StatusKind::DoneUnchecked);
        assert_ne!(passed.headline, skipped.headline);
    }
}
