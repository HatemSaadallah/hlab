//! The planner behind a plan review: what its agent is doing, starting it again, and
//! approving or discarding its plan (§11).
//!
//! Approving and discarding write the project's files under its lock, which can wait
//! seconds for another Assay process, so that part runs off the workspace thread; only
//! the agent and selection updates around it run there.

use std::path::Path;

use rlab_app::agents::AgentCommand;
use rlab_app::agents::state::AgentState;
use rlab_app::workspace::{Workspace, is_discarded_plan};
use rlab_core::project::plan::{self, WorkflowManifest};
use serde::Serialize;
use tauri::State;

use crate::engine::Engine;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum PlannerState {
    /// Working on a turn: reading the request, drafting or revising the plan.
    Working,
    /// Its turn ended, or it asked something: it waits for the researcher in the chat.
    WaitingForYou,
    /// Waiting for a free agent slot.
    Queued,
    /// Its backend is at its usage limit.
    AtLimit,
    /// Not running: it stopped, never started, or could not start.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlannerStatus {
    pub state: PlannerState,
    /// What the review says while there is no plan yet.
    pub headline: String,
    pub detail: String,
}

/// Start the planner again after it stopped before proposing a plan.
#[tauri::command]
#[specta::specta]
pub async fn restart_planner(engine: State<'_, Engine>, planner_id: String) -> Result<(), String> {
    engine
        .call(move |workspace| restart(workspace, &planner_id))
        .await?
}

/// Approve the reviewed revision and start the workflow's first substeps.
#[tauri::command]
#[specta::specta]
pub async fn approve_plan(
    engine: State<'_, Engine>,
    planner_id: String,
    revision: String,
) -> Result<(), String> {
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    let (project, planner) = (root.clone(), planner_id.clone());
    let workflow = super::off_engine(move || approve_files(&project, &planner, &revision)).await?;
    engine
        .call(move |workspace| {
            if workspace.root == root {
                workspace.plan_approved(&planner_id, &workflow);
            }
        })
        .await
}

/// Throw the plan away so a new prompt can be planned.
#[tauri::command]
#[specta::specta]
pub async fn discard_plan(engine: State<'_, Engine>, planner_id: String) -> Result<(), String> {
    let planner = planner_id.clone();
    let root = engine
        .call(move |workspace| {
            workspace.agents.discard(&planner);
            workspace.root.clone()
        })
        .await?;
    let project = root.clone();
    super::off_engine(move || {
        plan::discard_planner(&project, &planner_id).map_err(|err| super::sentence(&err))
    })
    .await?;
    engine
        .call(move |workspace| {
            if workspace.root == root {
                workspace.plan_discarded();
            }
        })
        .await
}

/// The file step of approving: refused, with the reason, when the plan changed since
/// the review, another workflow is still running, or the files cannot be written.
fn approve_files(
    root: &Path,
    planner_id: &str,
    revision: &str,
) -> Result<WorkflowManifest, String> {
    plan::approve(root, planner_id, revision).map_err(|err| super::sentence(&err))
}

fn restart(workspace: &mut Workspace, planner_id: &str) -> Result<(), String> {
    let still_planning = workspace
        .project
        .as_ref()
        .and_then(|project| project.card(planner_id))
        .is_some_and(|card| plan::is_planner(card) && !is_discarded_plan(card));
    if !still_planning {
        return Err("This plan is no longer being drafted.".to_string());
    }
    let before = workspace.error.clone();
    workspace.command(planner_id, AgentCommand::Start);
    super::new_error(workspace, before)
}

pub fn planner_running(workspace: &Workspace, planner_id: &str) -> bool {
    workspace
        .agents
        .live
        .get(planner_id)
        .is_some_and(|live| live.running())
}

/// What the planner's agent is doing, in the review's words.
pub fn planner_status(workspace: &Workspace, planner_id: &str) -> PlannerStatus {
    let (state, headline, detail) = match workspace.agents.state(planner_id) {
        AgentState::Working { .. } => (
            PlannerState::Working,
            "Planning",
            "The planner is reading your request and the project. Its proposed workflow appears here for you to review. Nothing runs until you approve it.",
        ),
        AgentState::NeedsYou => (
            PlannerState::WaitingForYou,
            "The planner asked you something",
            "Answer it in the chat, and the planner carries on with the plan.",
        ),
        AgentState::Idle => (
            PlannerState::WaitingForYou,
            "The planner is waiting for you",
            "It ended its turn without proposing a workflow. Reply in the chat to tell it what to change or to carry on.",
        ),
        AgentState::Queued => (
            PlannerState::Queued,
            "Waiting for a free agent slot",
            "Every agent slot is in use. The planner starts as soon as one frees up.",
        ),
        AgentState::LimitReached | AgentState::Snoozed { .. } => (
            PlannerState::AtLimit,
            "The planner reached its usage limit",
            "It carries on when the limit resets. The chat offers to continue on another backend.",
        ),
        AgentState::NotStarted | AgentState::Stopped => (
            PlannerState::Stopped,
            "The planner stopped before proposing a plan",
            "Start it again to have it draft the workflow, or discard this plan.",
        ),
    };
    PlannerStatus {
        state,
        headline: headline.to_string(),
        detail: detail.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{drafted_plan, project};
    use super::*;

    #[test]
    fn a_planner_without_a_session_is_stopped_and_can_be_started_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        let status = planner_status(&workspace, &planner);
        assert_eq!(status.state, PlannerState::Stopped);
        assert_eq!(
            status.headline,
            "The planner stopped before proposing a plan"
        );
    }

    #[test]
    fn a_planner_waiting_for_a_slot_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        workspace.agents.queue.push_back(planner.clone());
        assert_eq!(
            planner_status(&workspace, &planner).state,
            PlannerState::Queued
        );
    }

    #[test]
    fn a_discarded_plan_is_not_started_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        plan::discard_planner(dir.path(), &planner).unwrap();
        workspace.reload();
        assert_eq!(
            restart(&mut workspace, &planner),
            Err("This plan is no longer being drafted.".to_string())
        );
        assert!(!workspace.agents.live.contains_key(&planner));
    }

    #[test]
    fn approving_a_stale_revision_fails_even_after_an_earlier_workflow_finished() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let first = drafted_plan(&mut workspace);
        let revision = plan::load_draft(dir.path(), &first)
            .unwrap()
            .unwrap()
            .revision;
        plan::approve(dir.path(), &first, &revision).unwrap();
        plan::abandon_workflow(dir.path()).unwrap();
        let second = plan::start_planning(dir.path(), "Try LPL on STL-10").unwrap();
        plan::propose(
            dir.path(),
            &second.meta.id,
            &super::super::testing::proposal(),
        )
        .unwrap();
        workspace.reload();
        assert!(
            workspace.workflow.is_some(),
            "the finished workflow is loaded"
        );

        let refused = approve_files(dir.path(), &second.meta.id, "an older revision").unwrap_err();

        assert!(
            refused.starts_with("The plan changed after you reviewed it"),
            "{refused}"
        );
    }
}
