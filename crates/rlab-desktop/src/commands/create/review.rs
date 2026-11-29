//! Reviewing the planner's proposed workflow, and sending the planner one note about
//! several steps (§11). Approving and discarding are in `planner.rs`.

use std::collections::BTreeSet;

use rlab_app::agents::AgentCommand;
use rlab_app::review::{StepRef, label, note_message, revision_note_message};
use rlab_app::workspace::Workspace;
pub use rlab_core::project::plan::Draft;
use rlab_core::project::plan::{self, MajorStep, Proposal, Substep};
use rlab_core::types::StepKind;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::planner::{PlannerStatus, planner_running, planner_status};
use super::revision_review::{self, ProposedRevision};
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
    /// What the planner's agent is doing: still planning, waiting, or stopped.
    pub planner: PlannerStatus,
    /// The planner drafts a change to the approved workflow rather than a new one.
    pub is_revision: bool,
    /// Its proposed change, once it has submitted one (`plan` is then empty).
    pub revision: Option<ProposedRevision>,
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
    let id = planner_id.clone();
    let read = engine
        .read(
            move |workspace| match revision_review::snapshot(workspace, &id) {
                Some(snapshot) => Ok(Read::Revision(Box::new(snapshot))),
                None => review_of(workspace, &id).map(|review| Read::Plain(Box::new(review))),
            },
        )
        .await??;
    match read {
        Read::Plain(review) => Ok(*review),
        Read::Revision(snapshot) => {
            super::off_engine(move || revision_review::review(&snapshot, &planner_id)).await
        }
    }
}

/// A plan's review is read at once; a change's diff is built off the workspace thread.
enum Read {
    Plain(Box<PlanReview>),
    Revision(Box<revision_review::Snapshot>),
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
        planner: planner_status(workspace, planner_id),
        is_revision: false,
        revision: None,
    })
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
    let selected: BTreeSet<StepRef> = steps.iter().map(step_ref).collect();
    let message = match super::revision_review::changed_workflow(workspace, planner_id)? {
        Some(workflow) => revision_note_message(&workflow, &selected, note),
        None => {
            let draft = plan::load_draft(&workspace.root, planner_id)
                .map_err(|err| err.to_string())?
                .ok_or_else(|| "This plan is no longer waiting for review.".to_string())?;
            note_message(&draft.proposal, &selected, note)
        }
    };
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

pub(super) fn proposed_plan(draft: &Draft) -> ProposedPlan {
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
        asks: each_once(&step.ask),
        gate: step
            .gate
            .map(|gate| format!("Gate {gate}: {}", gate.title())),
        estimate: step
            .estimate_minutes
            .map(|minutes| format!("about {}", duration(minutes))),
    }
}

/// The planner may repeat a question; the review lists it once.
fn each_once(questions: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    questions
        .iter()
        .filter(|question| seen.insert(question.trim().to_string()))
        .cloned()
        .collect()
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

pub(super) fn duration(minutes: u32) -> String {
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
#[path = "review_tests.rs"]
mod tests;
