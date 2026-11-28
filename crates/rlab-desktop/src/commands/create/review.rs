//! Reviewing the planner's proposed workflow: approve it, discard it, or send the planner
//! one note about several steps (§11).

use std::collections::BTreeSet;

use rlab_app::agents::AgentCommand;
use rlab_app::review::{StepRef, label, note_message};
use rlab_app::workspace::Workspace;
use rlab_core::project::plan::{self, Draft, MajorStep, Proposal, Substep};
use rlab_core::types::StepKind;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::engine::Engine;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlannedSubstep {
    pub id: String,
    pub title: String,
    pub summary: String,
    /// "Work", "Run", "Asks you", "Gate".
    pub kind: String,
    /// When it starts: "Starts right away, alongside other ready substeps" or "After …".
    pub starts: String,
    pub depends_on: Vec<String>,
    pub produces: Vec<String>,
    /// What it will ask the researcher.
    pub asks: Vec<String>,
    /// "Gate G2: Run produced".
    pub gate: Option<String>,
    /// The planner's estimate, e.g. "about 1 h 35 min".
    pub estimate: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlannedMajorStep {
    pub id: String,
    pub title: String,
    pub summary: String,
    /// How the step reads on a note's chip.
    pub label: String,
    pub substeps: Vec<PlannedSubstep>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanNode {
    pub substep_id: String,
    pub title: String,
    /// Index of its major step, for its colour.
    pub major: u32,
    pub column: u32,
    pub row: u32,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanEdge {
    /// Indices into the nodes: the prerequisite and the substep waiting on it.
    pub from: u32,
    pub to: u32,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanGraph {
    pub nodes: Vec<PlanNode>,
    pub edges: Vec<PlanEdge>,
    pub columns: u32,
    pub rows: u32,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProposedPlan {
    pub title: String,
    pub summary: String,
    /// The revision being reviewed; approving names it so a newer one is never approved
    /// unseen.
    pub revision: String,
    pub substep_count: u32,
    /// Substeps that start as soon as the workflow is approved.
    pub ready_count: u32,
    pub major_steps: Vec<PlannedMajorStep>,
    pub graph: PlanGraph,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanReview {
    /// None while the planner is still reading the request.
    pub plan: Option<ProposedPlan>,
    /// Whether the planner's agent is running, so a note reaches it at once.
    pub planner_running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum StepLevel {
    Major,
    Substep,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SelectedStep {
    pub level: StepLevel,
    pub id: String,
}

/// The planner's latest proposal for `planner_id`, ready to review.
#[tauri::command]
#[specta::specta]
pub async fn plan_review(
    engine: State<'_, Engine>,
    planner_id: String,
) -> Result<PlanReview, String> {
    engine
        .read(move |workspace| review_of(workspace, &planner_id))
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
    engine
        .call(move |workspace| {
            workspace.approve_plan(&planner_id, &revision);
            if workspace.workflow.is_some() {
                Ok(())
            } else {
                Err(workspace.error.take().unwrap_or_else(|| {
                    "The workflow was not approved. Review the latest plan and try again."
                        .to_string()
                }))
            }
        })
        .await?
}

/// Throw the plan away so a new prompt can be planned.
#[tauri::command]
#[specta::specta]
pub async fn discard_plan(engine: State<'_, Engine>, planner_id: String) -> Result<(), String> {
    engine
        .call(move |workspace| {
            let before = workspace.error.clone();
            workspace.discard_plan(&planner_id);
            super::new_error(workspace, before)
        })
        .await?
}

/// Send the planner one note about the selected steps.
#[tauri::command]
#[specta::specta]
pub async fn send_plan_note(
    engine: State<'_, Engine>,
    planner_id: String,
    steps: Vec<SelectedStep>,
    note: String,
) -> Result<(), String> {
    engine
        .call(move |workspace| send_note(workspace, &planner_id, &steps, &note))
        .await?
}

fn review_of(workspace: &Workspace, planner_id: &str) -> Result<PlanReview, String> {
    let draft = plan::load_draft(&workspace.root, planner_id).map_err(|err| err.to_string())?;
    Ok(PlanReview {
        plan: draft.as_ref().map(proposed_plan),
        planner_running: planner_running(workspace, planner_id),
    })
}

fn planner_running(workspace: &Workspace, planner_id: &str) -> bool {
    workspace
        .agents
        .live
        .get(planner_id)
        .is_some_and(|live| live.running())
}

fn send_note(
    workspace: &mut Workspace,
    planner_id: &str,
    steps: &[SelectedStep],
    note: &str,
) -> Result<(), String> {
    if note.trim().is_empty() {
        return Err("Write a note before sending it.".to_string());
    }
    if steps.is_empty() {
        return Err("Select the steps the note is about.".to_string());
    }
    let draft = plan::load_draft(&workspace.root, planner_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "This plan is no longer waiting for review.".to_string())?;
    let selected: BTreeSet<StepRef> = steps.iter().map(step_ref).collect();
    let message = note_message(&draft.proposal, &selected, note);
    let running = planner_running(workspace, planner_id);
    let before = workspace.error.clone();
    workspace.command(planner_id, message_command(running, message));
    super::new_error(workspace, before)
}

/// A running agent gets the message now; a stopped one starts with it.
fn message_command(running: bool, message: String) -> AgentCommand {
    if running {
        AgentCommand::Send(message)
    } else {
        AgentCommand::StartWith(message)
    }
}

fn step_ref(step: &SelectedStep) -> StepRef {
    match step.level {
        StepLevel::Major => StepRef::Major(step.id.clone()),
        StepLevel::Substep => StepRef::Substep(step.id.clone()),
    }
}

fn proposed_plan(draft: &Draft) -> ProposedPlan {
    let proposal = &draft.proposal;
    ProposedPlan {
        title: proposal.title.clone(),
        summary: proposal.summary.clone(),
        revision: draft.revision.clone(),
        substep_count: proposal.substeps().count() as u32,
        ready_count: proposal
            .substeps()
            .filter(|(_, substep)| substep.depends_on.is_empty())
            .count() as u32,
        major_steps: proposal
            .major_steps
            .iter()
            .map(|major| planned_major(proposal, major))
            .collect(),
        graph: graph_of(proposal),
    }
}

fn planned_major(proposal: &Proposal, major: &MajorStep) -> PlannedMajorStep {
    PlannedMajorStep {
        id: major.id.clone(),
        title: major.title.clone(),
        summary: major.summary.clone(),
        label: label(proposal, &StepRef::Major(major.id.clone())),
        substeps: major
            .substeps
            .iter()
            .map(|substep| planned_substep(proposal, substep))
            .collect(),
    }
}

fn planned_substep(proposal: &Proposal, step: &Substep) -> PlannedSubstep {
    PlannedSubstep {
        id: step.id.clone(),
        title: step.title.clone(),
        summary: step.summary.clone(),
        kind: kind_label(step.kind).to_string(),
        starts: starts(proposal, step),
        depends_on: step.depends_on.clone(),
        produces: step.produces.clone(),
        asks: step.ask.clone(),
        gate: step
            .gate
            .map(|gate| format!("Gate {gate}: {}", gate.title())),
        estimate: step
            .estimate_minutes
            .map(|minutes| format!("about {}", duration(minutes))),
    }
}

fn kind_label(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Work => "Work",
        StepKind::Ask => "Asks you",
        StepKind::Run => "Run",
        StepKind::Gate => "Gate",
        StepKind::Check => "Check",
    }
}

fn starts(proposal: &Proposal, step: &Substep) -> String {
    if step.depends_on.is_empty() {
        return "Starts right away, alongside other ready substeps".to_string();
    }
    let names: Vec<&str> = step
        .depends_on
        .iter()
        .map(|id| {
            proposal
                .substep(id)
                .map_or(id.as_str(), |dep| dep.title.as_str())
        })
        .collect();
    format!("After {}", names.join(", "))
}

fn duration(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

fn graph_of(proposal: &Proposal) -> PlanGraph {
    let layout = rlab_app::graph::layout(proposal);
    PlanGraph {
        nodes: layout
            .nodes
            .iter()
            .map(|placement| PlanNode {
                title: proposal
                    .substep(&placement.substep)
                    .map_or_else(|| placement.substep.clone(), |step| step.title.clone()),
                substep_id: placement.substep.clone(),
                major: placement.major as u32,
                column: placement.column as u32,
                row: placement.row as u32,
            })
            .collect(),
        edges: layout
            .edges
            .iter()
            .map(|&(from, to)| PlanEdge {
                from: from as u32,
                to: to as u32,
            })
            .collect(),
        columns: layout.columns as u32,
        rows: layout.rows as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{drafted_plan, project};
    use super::*;

    #[test]
    fn a_planner_without_a_draft_is_still_planning() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = plan::start_planning(dir.path(), "Reproduce LPL").unwrap();
        workspace.reload();
        let review = review_of(&workspace, &planner.meta.id).unwrap();
        assert!(review.plan.is_none());
        assert!(!review.planner_running);
    }

    #[test]
    fn the_review_reads_each_substep_in_plain_words() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        let plan = review_of(&workspace, &planner).unwrap().plan.unwrap();
        assert_eq!(plan.title, "Reproduce LPL");
        assert_eq!(plan.substep_count, 2);
        assert_eq!(plan.ready_count, 1);
        assert_eq!(plan.major_steps[0].label, "Setup (whole step)");
        let data = &plan.major_steps[0].substeps[0];
        assert_eq!(
            data.starts,
            "Starts right away, alongside other ready substeps"
        );
        let train = &plan.major_steps[1].substeps[0];
        assert_eq!(train.kind, "Run");
        assert_eq!(train.starts, "After Prepare CIFAR-10");
        assert_eq!(train.gate.as_deref(), Some("Gate G2: Run produced"));
        assert_eq!(train.estimate.as_deref(), Some("about 1 h 35 min"));
        assert_eq!(train.produces, ["results/baseline.json"]);
    }

    #[test]
    fn the_graph_places_a_dependent_substep_to_the_right() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        let graph = review_of(&workspace, &planner).unwrap().plan.unwrap().graph;
        assert_eq!(graph.columns, 2);
        let column = |id: &str| {
            graph
                .nodes
                .iter()
                .find(|n| n.substep_id == id)
                .unwrap()
                .column
        };
        assert!(column("train") > column("data"));
        assert_eq!(graph.edges.len(), 1);
        let edge = &graph.edges[0];
        assert_eq!(graph.nodes[edge.from as usize].substep_id, "data");
        assert_eq!(graph.nodes[edge.to as usize].substep_id, "train");
    }

    #[test]
    fn durations_read_in_hours_and_minutes() {
        assert_eq!(duration(45), "45 min");
        assert_eq!(duration(120), "2 h");
        assert_eq!(duration(95), "1 h 35 min");
    }

    #[test]
    fn a_running_planner_gets_the_note_and_a_stopped_one_starts_with_it() {
        let running = message_command(true, "note".to_string());
        assert!(matches!(running, AgentCommand::Send(text) if text == "note"));
        let stopped = message_command(false, "note".to_string());
        assert!(matches!(stopped, AgentCommand::StartWith(text) if text == "note"));
    }

    #[test]
    fn an_empty_note_is_refused_before_anything_is_sent() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        let steps = [SelectedStep {
            level: StepLevel::Substep,
            id: "data".to_string(),
        }];
        let refused = send_note(&mut workspace, &planner, &steps, "   ");
        assert_eq!(refused, Err("Write a note before sending it.".to_string()));
        let refused = send_note(&mut workspace, &planner, &[], "Use the HPC");
        assert_eq!(
            refused,
            Err("Select the steps the note is about.".to_string())
        );
    }

    #[test]
    fn a_note_on_a_discarded_plan_says_the_plan_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        plan::discard_planner(dir.path(), &planner).unwrap();
        let steps = [SelectedStep {
            level: StepLevel::Major,
            id: "setup".to_string(),
        }];
        let refused = send_note(&mut workspace, &planner, &steps, "Use the HPC");
        assert_eq!(
            refused,
            Err("This plan is no longer waiting for review.".to_string())
        );
    }

    #[test]
    fn discarding_a_plan_frees_the_project_for_another() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        let planner = drafted_plan(&mut workspace);
        workspace.discard_plan(&planner);
        assert_eq!(workspace.error, None);
        assert!(review_of(&workspace, &planner).unwrap().plan.is_none());
        assert_eq!(super::super::plan_blocked(&workspace), None);
    }
}
