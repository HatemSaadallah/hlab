//! New project, plan from prompt, plan review, resume banner, menus and shortcuts
//! (docs/ui-inventory.md §10, §11, §25, §26, §29, §30).
//!
//! [`create_status`] is the one view model the area's always-visible parts read: whether
//! there is a project to plan in, what was cut off when Assay closed, and what the menus
//! may offer.

pub mod bulk;
pub mod folder;
pub mod planner;
pub mod project;
pub mod prompt;
pub mod review;
pub mod revision;
pub mod revision_review;
pub mod revision_rewired;
pub mod revision_work;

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
pub struct CreateStatus {
    /// The open folder, so a screen can tell one project from the next.
    pub root: String,
    pub has_project: bool,
    /// A project with no cards and no workflow yet: the place for the first prompt.
    pub empty_project: bool,
    /// The approved workflow's title, while one exists.
    pub workflow: Option<String>,
    /// Whether that workflow still has unsettled substeps, so it can be abandoned.
    pub workflow_running: bool,
    /// Why a new plan cannot start right now, in the researcher's words.
    pub plan_blocked: Option<String>,
    /// Why the approved workflow cannot be changed right now, in the researcher's words.
    pub revise_blocked: Option<String>,
    /// The planner drafting a change to the workflow, so its review can be opened.
    pub revising: Option<String>,
    /// The approved workflow's revision: 1 until a change is approved.
    pub workflow_revision: Option<u32>,
    /// Agents "Stop all agents" would stop: running, or waiting for a session slot.
    pub active_agents: u32,
    /// Agents that were working when Assay last closed.
    pub interrupted: Vec<InterruptedAgent>,
}

/// What the create area and the menus need to know about the open project.
#[tauri::command]
#[specta::specta]
pub async fn create_status(engine: State<'_, Engine>) -> Result<CreateStatus, String> {
    engine.read(status_of).await
}

fn status_of(workspace: &Workspace) -> CreateStatus {
    let empty_project = workspace
        .project
        .as_ref()
        .is_some_and(|project| project.cards.is_empty())
        && workspace.workflow.is_none();
    CreateStatus {
        root: workspace.root.display().to_string(),
        has_project: workspace.has_project() && workspace.project.is_some(),
        empty_project,
        workflow: workspace
            .workflow
            .as_ref()
            .map(|workflow| workflow.proposal.title.clone()),
        workflow_running: workspace.workflow_running(),
        plan_blocked: plan_blocked(workspace),
        revise_blocked: revise_blocked(workspace),
        revising: revising(workspace),
        workflow_revision: workspace
            .workflow
            .as_ref()
            .map(|workflow| workflow.revision),
        active_agents: workspace.active_agents() as u32,
        interrupted: workspace
            .interrupted
            .pending
            .iter()
            .map(|card| InterruptedAgent {
                card_id: card.clone(),
                title: agent_title(workspace, card),
            })
            .collect(),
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
            "The workflow “{}” is still running. Change it with Change the workflow, let it finish, or abandon it from the Workflow menu, before planning another.",
            workflow.proposal.title
        )
    })
}

/// The same refusals `revision::start_revision` makes, worded for the request dialog.
fn revise_blocked(workspace: &Workspace) -> Option<String> {
    let project = workspace.project.as_ref()?;
    if workspace.workflow.is_none() {
        return Some(
            "There is no approved workflow to change yet. Plan one from a prompt first."
                .to_string(),
        );
    }
    let planner = plan::active_planner(project)?;
    Some(if plan::revision::is_revision_planner(planner) {
        format!(
            "A change is already being drafted: “{}”. Approve or discard it before asking for another.",
            planner.meta.title
        )
    } else {
        format!(
            "“{}” is still being planned. Approve or discard that plan first.",
            planner.meta.title
        )
    })
}

/// The planner drafting a change to the workflow, if one is.
fn revising(workspace: &Workspace) -> Option<String> {
    let planner = plan::active_planner(workspace.project.as_ref()?)?;
    plan::revision::is_revision_planner(planner).then(|| planner.meta.id.clone())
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

/// Run `work` on a blocking thread: writes that take the project lock (which can wait
/// seconds for another Assay process), git, or walking a folder. None of it may hold up
/// the workspace thread.
async fn off_engine<R: Send + 'static>(
    work: impl FnOnce() -> Result<R, String> + Send + 'static,
) -> Result<R, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("Assay could not finish that: {err}"))?
}

/// An rlab-core error ("the plan changed after you reviewed it; …") as a sentence for
/// the screen, without the "Configuration:" its refusals carry.
fn sentence(error: &rlab_core::Error) -> String {
    let text = match error {
        rlab_core::Error::Config(text) => text.clone(),
        other => other.to_string(),
    };
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return text;
    };
    let mut shown: String = first.to_uppercase().chain(chars).collect();
    if !shown.ends_with(['.', '!', '?']) {
        shown.push('.');
    }
    shown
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

    /// A fresh project in `dir`, opened like the app opens one. Its agents run `true`,
    /// which exits at once, so a test never starts a real coding agent.
    pub fn project(dir: &Path) -> Workspace {
        rlab_core::project::scaffold::init(dir, None).unwrap();
        let mut workspace = Workspace::open(dir, Arc::new(|| {}));
        let stand_in = std::path::PathBuf::from("true");
        workspace.agents.binaries.claude = stand_in.clone();
        workspace.agents.binaries.codex = stand_in.clone();
        workspace.agents.binaries.agy = stand_in;
        workspace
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
    fn a_core_refusal_reads_as_a_sentence() {
        let refusal = rlab_core::Error::Config("the plan changed after you reviewed it".into());
        assert_eq!(
            sentence(&refusal),
            "The plan changed after you reviewed it."
        );
    }

    #[test]
    fn a_finished_workflow_cannot_be_abandoned_and_stop_all_counts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        let revision = plan::load_draft(dir.path(), &planner)
            .unwrap()
            .unwrap()
            .revision;
        plan::approve(dir.path(), &planner, &revision).unwrap();
        workspace.reload();
        assert!(status_of(&workspace).workflow_running);
        plan::abandon_workflow(dir.path()).unwrap();
        workspace.reload();
        let status = status_of(&workspace);
        assert_eq!(status.workflow.as_deref(), Some("Reproduce LPL"));
        assert!(!status.workflow_running);
        assert_eq!(status.active_agents, 0);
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
