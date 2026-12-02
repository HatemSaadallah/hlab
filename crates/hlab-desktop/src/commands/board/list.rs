//! The board in the left column: the workflow's major steps with their substeps and live
//! status, then planners and earlier tasks.

use std::collections::HashMap;

use hlab_app::graph::{SubstepStatus, substep_statuses};
use hlab_app::workspace::{Workspace, is_discarded_plan};
use hlab_core::project::Project;
use hlab_core::project::card::Card;
use hlab_core::project::plan::{MajorStep, WorkflowManifest, is_planner};
use hlab_core::project::settings::AgentSettings;
use hlab_core::types::AgentBackend;
use serde::Serialize;

use super::status::{
    AgentMarker, StatusGroup, SubstepState, TokenView, activity_of, backend_badge, group_of,
    marker_of, token_view,
};

/// How much of the workflow summary shows before "More".
const SUMMARY_PREVIEW: usize = 120;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BoardView {
    pub has_project: bool,
    pub workflow: Option<BoardWorkflow>,
    /// Planners and tasks from before the workflow, below it.
    pub others: Vec<BoardCard>,
    pub selected_card: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BoardWorkflow {
    pub title: String,
    pub summary: String,
    /// The summary cut short, when it is long enough to need "More".
    pub summary_preview: Option<String>,
    pub done: u32,
    pub total: u32,
    pub groups: Vec<BoardGroup>,
    /// 1 until a change to the workflow is approved.
    pub revision: u32,
}

/// One major step and its substeps.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BoardGroup {
    pub id: String,
    pub title: String,
    /// Plan order, which picks the major step's colour.
    pub index: u32,
    pub done: u32,
    pub substeps: Vec<BoardSubstep>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BoardSubstep {
    pub substep_id: String,
    pub card_id: String,
    pub title: String,
    pub status: SubstepState,
    pub status_label: String,
    pub group: StatusGroup,
    /// What its agent is doing right now.
    pub activity: Option<String>,
    /// The backend it runs on, when that is not the project's default.
    pub backend: Option<String>,
    /// Its own ETA; `None` once it is finished.
    pub eta: Option<super::eta::StepEta>,
    /// Tokens spent on this substep across its turns, when recorded.
    pub tokens: Option<TokenView>,
}

#[derive(Debug, Clone, Copy, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum CardRole {
    /// A planner drafting a workflow.
    Planning,
    /// A planner drafting a change to the approved workflow.
    Revising,
    /// A substep a revision replaced or removed.
    TakenOut,
    /// A task from before the workflow.
    PriorTask,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BoardCard {
    pub card_id: String,
    pub title: String,
    pub role: CardRole,
    pub agent: AgentMarker,
    pub activity: Option<String>,
}

pub fn board_of(workspace: &Workspace, settings: &AgentSettings) -> BoardView {
    let Some(project) = &workspace.project else {
        return BoardView {
            has_project: workspace.has_project(),
            workflow: None,
            others: Vec::new(),
            selected_card: None,
        };
    };
    BoardView {
        has_project: true,
        workflow: workspace
            .workflow
            .as_ref()
            .map(|workflow| workflow_of(workspace, project, workflow, settings)),
        others: others_of(workspace, project),
        selected_card: workspace.selection.card.clone(),
    }
}

/// What every row of the workflow is built from.
struct Rows<'a> {
    workspace: &'a Workspace,
    project: &'a Project,
    workflow: &'a WorkflowManifest,
    statuses: HashMap<String, SubstepStatus>,
    settings: &'a AgentSettings,
    etas: HashMap<String, super::eta::StepEta>,
}

fn workflow_of(
    workspace: &Workspace,
    project: &Project,
    workflow: &WorkflowManifest,
    settings: &AgentSettings,
) -> BoardWorkflow {
    let rows = Rows {
        workspace,
        project,
        workflow,
        statuses: substep_statuses(
            workflow,
            project,
            &workspace.agents,
            &workspace.cards_with_runs_going(),
            &workspace.cards_with_plan_reviews(),
        ),
        settings,
        etas: super::eta::step_etas(workspace),
    };
    let groups: Vec<BoardGroup> = workflow
        .proposal
        .major_steps
        .iter()
        .enumerate()
        .map(|(index, major)| rows.group(index, major))
        .collect();
    let total = groups.iter().map(|group| group.substeps.len() as u32).sum();
    let done = groups.iter().map(|group| group.done).sum();
    let summary = workflow.proposal.summary.clone();
    BoardWorkflow {
        title: workflow.proposal.title.clone(),
        summary_preview: preview(&summary),
        summary,
        done,
        total,
        groups,
        revision: workflow.revision,
    }
}

impl Rows<'_> {
    fn group(&self, index: usize, major: &MajorStep) -> BoardGroup {
        let substeps: Vec<BoardSubstep> = major
            .substeps
            .iter()
            .filter_map(|step| self.substep(&step.id, &step.title))
            .collect();
        BoardGroup {
            id: major.id.clone(),
            title: major.title.clone(),
            index: index as u32,
            done: substeps
                .iter()
                .filter(|row| row.status == SubstepState::Done)
                .count() as u32,
            substeps,
        }
    }

    /// Substeps whose task card is missing are left out.
    fn substep(&self, substep_id: &str, title: &str) -> Option<BoardSubstep> {
        let card_id = self.workflow.task_of(substep_id)?;
        self.project.card(card_id)?;
        let status = self
            .statuses
            .get(substep_id)
            .copied()
            .unwrap_or(SubstepStatus::Waiting);
        let state = self.workspace.agents.state(card_id);
        let backend = backend_of(self.workspace, self.settings, card_id);
        Some(BoardSubstep {
            substep_id: substep_id.to_string(),
            card_id: card_id.to_string(),
            title: title.to_string(),
            status: status.into(),
            status_label: status.label().to_string(),
            group: group_of(status),
            activity: activity_of(&state),
            backend: backend_badge(backend, self.settings.runs_on),
            eta: self.etas.get(substep_id).cloned(),
            tokens: token_view(hlab_core::agent::tokens::card_tokens_from_files(
                &self.workspace.root,
                card_id,
            )),
        })
    }
}

/// The backend a substep's agent is on: its running session's, else the one it would
/// start on (its own setting, or the fallback while one is in force).
fn backend_of(workspace: &Workspace, settings: &AgentSettings, card_id: &str) -> AgentBackend {
    let agents = &workspace.agents;
    agents
        .live
        .get(card_id)
        .filter(|live| live.running())
        .map_or_else(
            || agents.backend_to_start(settings.backend_for(card_id)),
            |live| live.backend(),
        )
}

fn others_of(workspace: &Workspace, project: &Project) -> Vec<BoardCard> {
    let workflow = workspace.workflow.as_ref();
    project
        .cards
        .iter()
        .filter_map(|card| {
            let role = role_of(card, workflow)?;
            let state = workspace.agents.state(&card.meta.id);
            Some(BoardCard {
                card_id: card.meta.id.clone(),
                title: card.meta.title.clone(),
                role,
                agent: marker_of(&state),
                activity: activity_of(&state),
            })
        })
        .collect()
}

/// Planners still drafting, substeps a revision took out (so their history and runs stay
/// in reach), and cards with no parent that are not the workflow itself. A discarded plan
/// stays in the history, not on the board.
fn role_of(card: &Card, workflow: Option<&WorkflowManifest>) -> Option<CardRole> {
    if is_planner(card) {
        let role = if hlab_core::project::plan::revision::is_revision_planner(card) {
            CardRole::Revising
        } else {
            CardRole::Planning
        };
        return (!is_discarded_plan(card)).then_some(role);
    }
    if workflow.is_some_and(|workflow| workflow.retired_task(&card.meta.id).is_some()) {
        return Some(CardRole::TakenOut);
    }
    let workflow_id = workflow.map(|workflow| &workflow.id);
    let prior = card.meta.parent.is_none() && workflow_id != Some(&card.meta.id);
    prior.then_some(CardRole::PriorTask)
}

/// The first part of a summary too long to show whole, ending in an ellipsis.
pub fn preview(summary: &str) -> Option<String> {
    if summary.chars().count() <= SUMMARY_PREVIEW {
        return None;
    }
    let mut short: String = summary.chars().take(SUMMARY_PREVIEW).collect();
    short.truncate(short.trim_end().len());
    short.push('…');
    Some(short)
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
    fn substeps_sit_under_their_major_step_with_their_live_status() {
        let dir = tempfile::tempdir().unwrap();
        fixture::workflow(dir.path());
        let workspace = open(dir.path());
        let board = board_of(&workspace, &AgentSettings::default());
        let workflow = board.workflow.unwrap();
        assert_eq!(workflow.title, "Compare learning rates");
        assert_eq!(workflow.total, 3);
        assert_eq!(workflow.done, 0);
        let titles: Vec<_> = workflow.groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Set up", "Train"]);
        let setup = &workflow.groups[0].substeps[0];
        assert_eq!(setup.status, SubstepState::Ready);
        assert_eq!(setup.status_label, "Ready");
        let train = &workflow.groups[1].substeps[0];
        assert_eq!(train.status, SubstepState::Waiting);
        assert_eq!(train.group, StatusGroup::Upcoming);
        assert_eq!(train.backend, None);
    }

    #[test]
    fn a_substep_on_another_backend_carries_a_badge() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = fixture::workflow(dir.path());
        let workspace = open(dir.path());
        let mut settings = AgentSettings::default();
        let task = manifest.task_of("data").unwrap().to_string();
        settings.substeps.insert(task.clone(), AgentBackend::Codex);
        let board = board_of(&workspace, &settings);
        let rows: Vec<_> = board
            .workflow
            .unwrap()
            .groups
            .into_iter()
            .flat_map(|g| g.substeps)
            .collect();
        let data = rows.iter().find(|row| row.card_id == task).unwrap();
        assert_eq!(data.backend.as_deref(), Some("Codex"));
        assert!(
            rows.iter()
                .filter(|row| row.card_id != task)
                .all(|row| row.backend.is_none())
        );
    }

    #[test]
    fn earlier_tasks_are_listed_below_the_workflow() {
        let dir = tempfile::tempdir().unwrap();
        scaffold::init(dir.path(), None).unwrap();
        let prior = scaffold::new_card(dir.path(), Kind::Experiment, "Baseline run", None).unwrap();
        fixture::workflow(dir.path());
        let board = board_of(&open(dir.path()), &AgentSettings::default());
        assert_eq!(board.others.len(), 1);
        assert_eq!(board.others[0].card_id, prior.meta.id);
        assert!(matches!(board.others[0].role, CardRole::PriorTask));
        assert_eq!(board.others[0].agent, AgentMarker::None);
    }

    #[test]
    fn a_substep_a_revision_took_out_stays_on_the_board_as_taken_out() {
        use hlab_core::project::plan::RetiredSubstep;
        let dir = tempfile::tempdir().unwrap();
        scaffold::init(dir.path(), None).unwrap();
        let old = scaffold::new_card(dir.path(), Kind::Experiment, "Probe notes", None).unwrap();
        let mut manifest = fixture::workflow(dir.path());
        manifest.revision = 2;
        manifest.retired.push(RetiredSubstep {
            substep: "notes".to_string(),
            title: "Probe notes".to_string(),
            task: old.meta.id.clone(),
            revision: 2,
            verdict: hlab_core::types::Verdict::Replace,
            reason: "A notebook replaces the notes".to_string(),
            replaced_by: Vec::new(),
        });
        let path = hlab_core::project::layout::workflow_path(dir.path());
        hlab_core::util::fs::write_json(&path, &manifest).unwrap();
        let board = board_of(&open(dir.path()), &AgentSettings::default());
        assert_eq!(board.others[0].card_id, old.meta.id);
        assert!(matches!(board.others[0].role, CardRole::TakenOut));
        assert_eq!(board.workflow.unwrap().revision, 2);
    }

    #[test]
    fn a_planner_is_listed_as_planning() {
        let dir = tempfile::tempdir().unwrap();
        scaffold::init(dir.path(), None).unwrap();
        let planner = hlab_core::project::plan::start_planning(dir.path(), "Try LPL").unwrap();
        let board = board_of(&open(dir.path()), &AgentSettings::default());
        assert!(board.workflow.is_none());
        assert_eq!(board.others[0].card_id, planner.meta.id);
        assert!(matches!(board.others[0].role, CardRole::Planning));
    }

    #[test]
    fn a_discarded_plan_leaves_the_board() {
        let dir = tempfile::tempdir().unwrap();
        scaffold::init(dir.path(), None).unwrap();
        let planner = hlab_core::project::plan::start_planning(dir.path(), "Try LPL").unwrap();
        hlab_core::project::plan::discard_planner(dir.path(), &planner.meta.id).unwrap();
        let board = board_of(&open(dir.path()), &AgentSettings::default());
        assert!(board.others.is_empty(), "{:?}", board.others);
    }

    #[test]
    fn a_folder_without_a_project_shows_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let board = board_of(&open(dir.path()), &AgentSettings::default());
        assert!(!board.has_project);
        assert!(board.workflow.is_none() && board.others.is_empty());
    }

    #[test]
    fn only_long_summaries_get_a_preview() {
        assert_eq!(preview("Short."), None);
        let long = "word ".repeat(40);
        let short = preview(&long).unwrap();
        assert!(short.ends_with("word…"));
        assert_eq!(short.chars().count(), SUMMARY_PREVIEW);
    }
}
