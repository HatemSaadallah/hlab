//! The Playbook tab: for a workflow task, the workflow graph and the substep it is; for
//! any task, its playbook steps.

use std::collections::{BTreeMap, HashMap};

use hlab_app::graph::{CustomPositions, SubstepStatus, substep_statuses};
use hlab_app::workspace::{Selection, Workspace, is_discarded_plan};
use hlab_core::project::Project;
use hlab_core::project::plan::{Proposal, WorkflowManifest, is_planner};
use serde::Serialize;

use super::graph::{GraphInput, WorkflowGraph, graph_of};
use super::status::{PlaybookStepKind, SubstepState, TokenView, step_label, token_view};
use crate::commands::shell::StepState;

/// What the tab is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum PlaybookKind {
    /// No card is selected.
    Nothing,
    /// A planner drafting a workflow: the plan review.
    Planner,
    /// A plan the researcher discarded: nothing to review any more.
    DiscardedPlan,
    /// One substep of the approved workflow.
    WorkflowTask,
    /// A task outside the workflow.
    Task,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookView {
    pub has_project: bool,
    pub kind: PlaybookKind,
    pub card_id: Option<String>,
    pub card_title: String,
    pub workflow: Option<PlaybookWorkflow>,
    pub steps: Vec<PlaybookStep>,
    /// The step whose events are unfolded.
    pub open_step: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookWorkflow {
    pub title: String,
    pub graph: WorkflowGraph,
    pub substep: Option<SubstepHeader>,
}

/// The selected substep, above its feed.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SubstepHeader {
    pub substep_id: String,
    pub title: String,
    pub summary: String,
    pub major_title: String,
    pub major_index: u32,
    pub status: SubstepState,
    pub status_label: String,
    /// Titles of the substeps it depends on.
    pub after: Vec<String>,
    /// Titles of those that have not passed their checks yet.
    pub waiting_on: Vec<String>,
    /// Its own ETA; `None` once it is finished.
    pub eta: Option<super::eta::StepEta>,
    /// Tokens spent on this substep across its turns, when recorded.
    pub tokens: Option<TokenView>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookStep {
    pub step_id: String,
    pub title: String,
    pub kind: PlaybookStepKind,
    pub state: StepState,
    pub state_label: String,
    pub event_count: u32,
    /// Tokens recorded specifically on this playbook step.
    pub tokens: Option<TokenView>,
}

/// What the workspace thread hands over; the graph is laid out afterwards, off it.
pub struct PlaybookParts {
    view: PlaybookView,
    workflow: Option<WorkflowParts>,
}

struct WorkflowParts {
    title: String,
    substep: Option<SubstepHeader>,
    proposal: Proposal,
    statuses: HashMap<String, SubstepStatus>,
    tasks: BTreeMap<String, String>,
    selected: Option<String>,
    etas: HashMap<String, super::eta::StepEta>,
}

impl PlaybookParts {
    fn without_workflow(view: PlaybookView) -> Self {
        PlaybookParts {
            view,
            workflow: None,
        }
    }

    /// The finished view, with tiles where `positions` put them.
    pub fn finish(self, positions: &CustomPositions) -> PlaybookView {
        let mut view = self.view;
        view.workflow = self.workflow.map(|parts| PlaybookWorkflow {
            graph: graph_of(&GraphInput {
                proposal: &parts.proposal,
                statuses: &parts.statuses,
                tasks: &parts.tasks,
                positions,
                selected: parts.selected.as_deref(),
                etas: &parts.etas,
            }),
            title: parts.title,
            substep: parts.substep,
        });
        view
    }
}

pub fn playbook_of(workspace: &Workspace) -> PlaybookParts {
    let mut view = PlaybookView {
        has_project: workspace.project.is_some(),
        kind: PlaybookKind::Nothing,
        card_id: None,
        card_title: String::new(),
        workflow: None,
        steps: Vec::new(),
        open_step: None,
    };
    let (Some(project), Some(card_view)) = (&workspace.project, &workspace.view) else {
        return PlaybookParts::without_workflow(view);
    };
    let card_id = card_view.card_id.clone();
    let Some(card) = project.card(&card_id) else {
        return PlaybookParts::without_workflow(view);
    };
    view.card_id = Some(card_id.clone());
    view.card_title = card.meta.title.clone();
    if is_planner(card) {
        view.kind = if is_discarded_plan(card) {
            PlaybookKind::DiscardedPlan
        } else {
            PlaybookKind::Planner
        };
        return PlaybookParts::without_workflow(view);
    }
    view.steps = steps_of(card_view);
    view.open_step = workspace.selection.step.clone();
    let workflow = workspace
        .workflow
        .as_ref()
        .filter(|workflow| workflow.tasks.values().any(|task| task == &card_id));
    let Some(workflow) = workflow else {
        view.kind = PlaybookKind::Task;
        return PlaybookParts::without_workflow(view);
    };
    view.kind = PlaybookKind::WorkflowTask;
    let statuses = substep_statuses(
        workflow,
        project,
        &workspace.agents,
        &workspace.cards_with_runs_going(),
        &workspace.cards_with_plan_reviews(),
    );
    let etas = super::eta::step_etas(workspace);
    let card_tokens = token_view(hlab_core::agent::tokens::card_tokens(
        &workspace.root,
        &card_id,
        &card_view.trace,
    ));
    let parts = WorkflowParts {
        title: workflow.proposal.title.clone(),
        substep: header_of(workflow, project, &statuses, &card_id).map(|mut header| {
            header.eta = etas.get(&header.substep_id).cloned();
            header.tokens = card_tokens;
            header
        }),
        proposal: workflow.proposal.clone(),
        statuses,
        tasks: workflow.tasks.clone(),
        selected: workflow
            .substep_of_task(&card_id)
            .map(|step| step.id.clone()),
        etas,
    };
    PlaybookParts {
        view,
        workflow: Some(parts),
    }
}

fn steps_of(card_view: &hlab_app::workspace::CardView) -> Vec<PlaybookStep> {
    let (_, by_step) = hlab_core::agent::tokens::from_trace(&card_view.trace);
    card_view
        .nodes
        .iter()
        .map(|node| {
            let usage = by_step.get(&node.step_id).copied().unwrap_or_default();
            PlaybookStep {
                step_id: node.step_id.clone(),
                title: node.title.clone(),
                kind: node.kind.into(),
                state: node.state.into(),
                state_label: step_label(node.state).to_string(),
                event_count: node.events.len() as u32,
                tokens: token_view(usage),
            }
        })
        .collect()
}

fn header_of(
    workflow: &WorkflowManifest,
    project: &Project,
    statuses: &HashMap<String, SubstepStatus>,
    card_id: &str,
) -> Option<SubstepHeader> {
    let proposal = &workflow.proposal;
    let (index, major, step) = proposal
        .major_steps
        .iter()
        .enumerate()
        .flat_map(|(index, major)| major.substeps.iter().map(move |step| (index, major, step)))
        .find(|(_, _, step)| workflow.task_of(&step.id) == Some(card_id))?;
    let title_of = |id: &String| {
        proposal
            .substep(id)
            .map_or_else(|| id.clone(), |s| s.title.clone())
    };
    let status = statuses
        .get(&step.id)
        .copied()
        .unwrap_or(SubstepStatus::Waiting);
    Some(SubstepHeader {
        substep_id: step.id.clone(),
        title: step.title.clone(),
        summary: step.summary.clone(),
        major_title: major.title.clone(),
        major_index: index as u32,
        status: status.into(),
        status_label: status.label().to_string(),
        after: step.depends_on.iter().map(title_of).collect(),
        waiting_on: workflow
            .waiting_on(project, &step.id)
            .iter()
            .map(title_of)
            .collect(),
        eta: None,
        tokens: None,
    })
}

/// Clicking the open step closes it again, and forgets the event picked inside it.
pub fn toggle_step(selection: &mut Selection, step_id: &str) {
    if selection.step.as_deref() == Some(step_id) {
        selection.step = None;
        selection.event = None;
    } else {
        selection.step = Some(step_id.to_string());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use hlab_core::project::scaffold;
    use hlab_core::types::Kind;

    use super::super::fixture;
    use super::*;

    fn open(dir: &std::path::Path) -> Workspace {
        Workspace::open(dir, Arc::new(|| {}))
    }

    #[test]
    fn a_workflow_task_shows_the_graph_and_its_substep() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = fixture::workflow(dir.path());
        let mut workspace = open(dir.path());
        workspace.select_card(manifest.task_of("train").unwrap());
        let view = playbook_of(&workspace).finish(&CustomPositions::new());
        assert_eq!(view.kind, PlaybookKind::WorkflowTask);
        assert_eq!(view.card_title, "Train three models");
        assert!(!view.steps.is_empty());
        let workflow = view.workflow.unwrap();
        assert_eq!(workflow.graph.tiles.len(), 3);
        let selected: Vec<_> = workflow.graph.tiles.iter().filter(|t| t.selected).collect();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].substep_id, "train");
        let header = workflow.substep.unwrap();
        assert_eq!(header.major_title, "Train");
        assert_eq!(header.status, SubstepState::Waiting);
        assert_eq!(header.after, ["Prepare the data", "Pin the environment"]);
        assert_eq!(header.waiting_on.len(), 2);
    }

    #[test]
    fn a_task_outside_the_workflow_shows_only_its_steps() {
        let dir = tempfile::tempdir().unwrap();
        scaffold::init(dir.path(), None).unwrap();
        let card = scaffold::new_card(dir.path(), Kind::Experiment, "Baseline", None).unwrap();
        let mut workspace = open(dir.path());
        workspace.select_card(&card.meta.id);
        let view = playbook_of(&workspace).finish(&CustomPositions::new());
        assert_eq!(view.kind, PlaybookKind::Task);
        assert!(view.workflow.is_none());
        let first = &view.steps[0];
        assert_eq!(first.state_label, "Current step");
        assert_eq!(first.kind, PlaybookStepKind::Work);
    }

    #[test]
    fn a_planner_shows_its_plan_review() {
        let dir = tempfile::tempdir().unwrap();
        scaffold::init(dir.path(), None).unwrap();
        let planner = hlab_core::project::plan::start_planning(dir.path(), "Try LPL").unwrap();
        let mut workspace = open(dir.path());
        workspace.select_card(&planner.meta.id);
        let view = playbook_of(&workspace).finish(&CustomPositions::new());
        assert_eq!(view.kind, PlaybookKind::Planner);
        assert_eq!(view.card_id.as_deref(), Some(planner.meta.id.as_str()));
        assert!(view.steps.is_empty());
    }

    #[test]
    fn a_discarded_plan_shows_no_review() {
        let dir = tempfile::tempdir().unwrap();
        scaffold::init(dir.path(), None).unwrap();
        let planner = hlab_core::project::plan::start_planning(dir.path(), "Try LPL").unwrap();
        hlab_core::project::plan::discard_planner(dir.path(), &planner.meta.id).unwrap();
        let mut workspace = open(dir.path());
        workspace.select_card(&planner.meta.id);
        let view = playbook_of(&workspace).finish(&CustomPositions::new());
        assert_eq!(view.kind, PlaybookKind::DiscardedPlan);
    }

    #[test]
    fn nothing_selected_without_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let view = playbook_of(&open(dir.path())).finish(&CustomPositions::new());
        assert!(!view.has_project);
        assert_eq!(view.kind, PlaybookKind::Nothing);
    }

    #[test]
    fn clicking_the_open_step_closes_it() {
        let mut selection = Selection {
            step: Some("work".into()),
            event: Some(3),
            ..Selection::default()
        };
        toggle_step(&mut selection, "check");
        assert_eq!(selection.step.as_deref(), Some("check"));
        assert_eq!(selection.event, Some(3));
        toggle_step(&mut selection, "check");
        assert_eq!(selection.step, None);
        assert_eq!(selection.event, None);
    }
}
