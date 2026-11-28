//! New project, plan from prompt, plan review, resume banner, menus and shortcuts
//! (docs/ui-inventory.md §10, §11, §25, §26, §29, §30).
//!
//! [`create_status`] is the one view model the area's always-visible parts read: whether
//! there is a project to plan in, what was cut off when rlab closed, and what the menus
//! may offer.

pub mod bulk;
pub mod project;
pub mod prompt;
pub mod review;

use rlab_app::agents::LEAD_ID;
use rlab_app::workspace::Workspace;
use rlab_core::project::plan;
use serde::Serialize;
use tauri::State;

use crate::engine::Engine;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct InterruptedAgent {
    pub card_id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CreateStatus {
    pub has_project: bool,
    /// A project with no cards and no workflow yet: the place for the first prompt.
    pub empty_project: bool,
    /// The approved workflow's title, while one exists.
    pub workflow: Option<String>,
    /// Why a new plan cannot start right now, in the researcher's words.
    pub plan_blocked: Option<String>,
    /// Agents with a live session (working, idle or waiting).
    pub live_agents: u32,
    /// Agents that were working when rlab last closed.
    pub interrupted: Vec<InterruptedAgent>,
    pub recent_projects: Vec<RecentProject>,
    /// Where a new project goes unless the researcher picks another folder.
    pub suggested_folder: String,
}

/// What the create area and the menus need to know about the open project.
#[tauri::command]
#[specta::specta]
pub async fn create_status(engine: State<'_, Engine>) -> Result<CreateStatus, String> {
    let mut status = engine.call(|workspace| status_of(workspace)).await?;
    // Reading the recent list touches only small files outside the workspace.
    status.recent_projects = project::recent_projects();
    Ok(status)
}

fn status_of(workspace: &Workspace) -> CreateStatus {
    let empty_project = workspace
        .project
        .as_ref()
        .is_some_and(|project| project.cards.is_empty())
        && workspace.workflow.is_none();
    CreateStatus {
        has_project: workspace.has_project() && workspace.project.is_some(),
        empty_project,
        workflow: workspace
            .workflow
            .as_ref()
            .map(|workflow| workflow.proposal.title.clone()),
        plan_blocked: plan_blocked(workspace),
        live_agents: workspace.agents.live.len() as u32,
        interrupted: workspace
            .interrupted
            .pending
            .iter()
            .map(|card| InterruptedAgent {
                card_id: card.clone(),
                title: agent_title(workspace, card),
            })
            .collect(),
        recent_projects: Vec::new(),
        suggested_folder: project::suggested_folder(),
    }
}

/// The same refusals `plan::start_planning` makes, worded for the composer.
fn plan_blocked(workspace: &Workspace) -> Option<String> {
    let project = workspace.project.as_ref()?;
    if let Some(planner) = plan::active_planner(project) {
        return Some(format!(
            "“{}” is still being planned. Approve or discard that plan before starting another.",
            planner.meta.title
        ));
    }
    let workflow = workspace.workflow.as_ref()?;
    (!workflow.is_finished(project)).then(|| {
        format!(
            "The workflow “{}” is still running. Let it finish, or abandon it from the Workflow menu, before planning another.",
            workflow.proposal.title
        )
    })
}

/// A readable name for the agent working on `card`.
fn agent_title(workspace: &Workspace, card: &str) -> String {
    if card == LEAD_ID {
        return "The lead".to_string();
    }
    workspace
        .project
        .as_ref()
        .and_then(|project| project.card(card))
        .map_or_else(|| card.to_string(), |found| found.meta.title.clone())
}

/// Turn a new workspace error into the command's error, so it shows next to the button
/// the researcher pressed instead of in the window-wide bar.
fn new_error(workspace: &mut Workspace, before: Option<String>) -> Result<(), String> {
    if workspace.error.is_some() && workspace.error != before {
        return Err(workspace.error.take().unwrap_or_default());
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;
    use std::sync::Arc;

    use rlab_app::workspace::Workspace;
    use rlab_core::project::plan::{MajorStep, Proposal, Substep};
    use rlab_core::types::{Gate, Kind, StepKind};

    /// A fresh project in `dir`, opened like the app opens one.
    pub fn project(dir: &Path) -> Workspace {
        rlab_core::project::scaffold::init(dir, None).unwrap();
        Workspace::open(dir, Arc::new(|| {}))
    }

    pub fn substep(id: &str, title: &str, depends_on: &[&str]) -> Substep {
        Substep {
            id: id.to_string(),
            title: title.to_string(),
            kind: StepKind::Work,
            summary: String::new(),
            depends_on: depends_on.iter().map(|dep| dep.to_string()).collect(),
            produces: Vec::new(),
            tools: Vec::new(),
            ask: Vec::new(),
            gate: None,
            subagent: None,
            estimate_minutes: None,
        }
    }

    /// Two major steps: data preparation, then a run that depends on it.
    pub fn proposal() -> Proposal {
        let mut train = substep("train", "Train the baseline", &["data"]);
        train.kind = StepKind::Run;
        train.gate = Some(Gate::G2);
        train.produces = vec!["results/baseline.json".to_string()];
        train.estimate_minutes = Some(95);
        Proposal {
            title: "Reproduce LPL".to_string(),
            kind: Kind::Reproduce,
            summary: "Rebuild the paper's ConvNet and match its numbers.".to_string(),
            major_steps: vec![
                MajorStep {
                    id: "setup".to_string(),
                    title: "Setup".to_string(),
                    summary: String::new(),
                    substeps: vec![substep("data", "Prepare CIFAR-10", &[])],
                },
                MajorStep {
                    id: "runs".to_string(),
                    title: "Runs".to_string(),
                    summary: "Train and compare.".to_string(),
                    substeps: vec![train],
                },
            ],
        }
    }

    /// A planner card with `proposal()` as its draft; returns the planner's id.
    pub fn drafted_plan(workspace: &mut Workspace) -> String {
        let planner =
            rlab_core::project::plan::start_planning(&workspace.root, "Reproduce LPL").unwrap();
        let id = planner.meta.id.clone();
        rlab_core::project::plan::propose(&workspace.root, &id, &proposal()).unwrap();
        workspace.reload();
        id
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{drafted_plan, project};
    use super::*;

    #[test]
    fn a_new_project_invites_the_first_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = project(dir.path());
        let status = status_of(&workspace);
        assert!(status.has_project);
        assert!(status.empty_project);
        assert_eq!(status.plan_blocked, None);
        assert!(status.interrupted.is_empty());
    }

    #[test]
    fn a_folder_without_a_project_is_not_an_empty_project() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path(), std::sync::Arc::new(|| {}));
        let status = status_of(&workspace);
        assert!(!status.has_project);
        assert!(!status.empty_project);
    }

    #[test]
    fn a_plan_being_drafted_blocks_another_and_names_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        drafted_plan(&mut workspace);
        let status = status_of(&workspace);
        assert!(!status.empty_project);
        let blocked = status.plan_blocked.unwrap();
        assert!(
            blocked.contains("“Reproduce LPL” is still being planned"),
            "{blocked}"
        );
    }

    #[test]
    fn interrupted_agents_are_named_by_their_card_or_as_the_lead() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        workspace.interrupted.pending = vec![LEAD_ID.to_string(), planner.clone()];
        let titles: Vec<String> = status_of(&workspace)
            .interrupted
            .into_iter()
            .map(|agent| agent.title)
            .collect();
        assert_eq!(titles, ["The lead", "Reproduce LPL"]);
    }

    #[test]
    fn only_an_error_raised_by_the_action_is_returned() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        workspace.error = Some("older problem".to_string());
        assert_eq!(
            new_error(&mut workspace, Some("older problem".to_string())),
            Ok(())
        );
        workspace.error = Some("it failed".to_string());
        let before = Some("older problem".to_string());
        assert_eq!(
            new_error(&mut workspace, before),
            Err("it failed".to_string())
        );
        assert_eq!(workspace.error, None);
    }
}
