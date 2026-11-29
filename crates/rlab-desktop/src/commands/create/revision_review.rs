//! Reviewing a proposed change to the approved workflow as a diff (§11): every substep
//! marked unchanged, redo, replaced, new, removed or out of date with the planner's
//! reason, the rule files it adds to, the running work it makes obsolete, and what it
//! does to the time left. The diff and estimate read every trace and run, so they are
//! built off the workspace thread from a snapshot.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use rlab_app::graph::{SubstepStatus, substep_statuses};
use rlab_app::workspace::Workspace;
use rlab_core::project::Project;
use rlab_core::project::plan::revision::{self, DiffEntry, RevisionDiff, RevisionDraft};
use rlab_core::project::plan::{MajorStep, Proposal, Substep, WorkflowManifest};
use rlab_core::types::ChangeKind;
use serde::Serialize;

use super::planner::{PlannerStatus, planner_running, planner_status};
use super::review::{Draft, PlanReview, ProposedPlan, duration, proposed_plan};
use super::revision_work::{
    EstimateChange, ObsoleteAgent, ObsoleteRun, estimate, obsolete_agents, obsolete_runs,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum SubstepChange {
    Unchanged,
    Redo,
    Replaced,
    New,
    Removed,
    OutOfDate,
}

impl From<ChangeKind> for SubstepChange {
    fn from(change: ChangeKind) -> Self {
        match change {
            ChangeKind::Unchanged => SubstepChange::Unchanged,
            ChangeKind::Redo => SubstepChange::Redo,
            ChangeKind::Replaced => SubstepChange::Replaced,
            ChangeKind::New => SubstepChange::New,
            ChangeKind::Removed => SubstepChange::Removed,
            ChangeKind::OutOfDate => SubstepChange::OutOfDate,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RevisedSubstep {
    pub id: String,
    pub title: String,
    pub change: SubstepChange,
    /// "Redo", "Out of date", …
    pub change_label: String,
    /// The planner's reason, or what made it out of date.
    pub reason: String,
    /// A change in what it builds on, e.g. no longer waiting for a substep being redone.
    pub rewired: Option<super::revision_rewired::Rewiring>,
    /// Where it stands now, e.g. "Done"; none for a new substep.
    pub now: Option<String>,
    /// Titles of the new substeps that replace it.
    pub replaced_by: Vec<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RevisedMajorStep {
    pub id: String,
    pub title: String,
    pub substeps: Vec<RevisedSubstep>,
}

#[derive(Debug, Clone, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChangeCounts {
    pub unchanged: u32,
    pub redo: u32,
    pub replaced: u32,
    pub new: u32,
    pub removed: u32,
    pub out_of_date: u32,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RuleEdit {
    pub file: String,
    pub change: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProposedRevision {
    pub summary: String,
    /// The draft being reviewed; approving names it so a newer one is never approved unseen.
    pub draft: String,
    pub from_revision: u32,
    pub to_revision: u32,
    /// The workflow as the change leaves it: its graph, and the steps notes can name.
    pub plan: ProposedPlan,
    /// The diff by major step of the changed workflow; substeps taken out come last.
    pub major_steps: Vec<RevisedMajorStep>,
    pub counts: ChangeCounts,
    pub rules: Vec<RuleEdit>,
    pub obsolete_agents: Vec<ObsoleteAgent>,
    pub obsolete_runs: Vec<ObsoleteRun>,
    pub estimate: Option<EstimateChange>,
    /// Workflow substeps on hold while the change is open: Assay starts none of them.
    pub held: u32,
    /// Why the change no longer fits the workflow (it finished or changed meanwhile).
    pub problem: Option<String>,
}

/// What the review needs from the workspace, taken in one quick read.
pub struct Snapshot {
    pub root: PathBuf,
    pub manifest: WorkflowManifest,
    pub project: Project,
    pub statuses: HashMap<String, SubstepStatus>,
    pub running: HashSet<String>,
    pub planner_running: bool,
    pub planner: PlannerStatus,
    pub held: u32,
}

/// A snapshot for `planner_id`, or `None` when it is not drafting a change.
pub fn snapshot(workspace: &Workspace, planner_id: &str) -> Option<Snapshot> {
    let project = workspace.project.as_ref()?;
    let planner = project.card(planner_id)?;
    if !revision::is_revision_planner(planner) {
        return None;
    }
    let manifest = workspace.workflow.clone()?;
    let running = workspace
        .agents
        .live
        .iter()
        .filter(|(_, live)| live.running())
        .map(|(id, _)| id.clone())
        .collect();
    let held = manifest
        .tasks
        .values()
        .filter(|task| workspace.agents.held.contains(task))
        .count() as u32;
    Some(Snapshot {
        root: workspace.root.clone(),
        statuses: substep_statuses(
            &manifest,
            project,
            &workspace.agents,
            &workspace.cards_with_runs_going(),
            &workspace.cards_with_plan_reviews(),
        ),
        project: project.clone(),
        manifest,
        running,
        planner_running: planner_running(workspace, planner_id),
        planner: revision_planner_status(planner_status(workspace, planner_id)),
        held,
    })
}

/// The planner's words, for a planner that drafts a change rather than a new workflow.
pub(super) fn revision_planner_status(mut status: PlannerStatus) -> PlannerStatus {
    status.headline = match status.headline.as_str() {
        "Planning" => "Drafting the change".to_string(),
        "The planner stopped before proposing a plan" => {
            "The planner stopped before proposing the change".to_string()
        }
        other => other.to_string(),
    };
    status.detail = status.detail.replace(
        "Its proposed workflow appears here for you to review. Nothing runs until you approve it.",
        "Its proposed change appears here as a diff of the workflow. Nothing changes until you approve it.",
    ).replace("draft the workflow, or discard this plan", "draft the change, or discard it");
    status
}

/// The review of a change, built from `snapshot` off the workspace thread.
pub fn review(snapshot: &Snapshot, planner_id: &str) -> Result<PlanReview, String> {
    Ok(PlanReview {
        plan: None,
        planner_running: snapshot.planner_running,
        planner: snapshot.planner.clone(),
        is_revision: true,
        revision: proposed_revision(snapshot, planner_id)?,
    })
}

/// The workflow as `planner_id`'s proposed change leaves it, for a note naming its
/// steps; `None` when the planner drafts a new workflow instead.
pub fn changed_workflow(
    workspace: &Workspace,
    planner_id: &str,
) -> Result<Option<Proposal>, String> {
    let revising = workspace
        .project
        .as_ref()
        .and_then(|project| project.card(planner_id))
        .is_some_and(revision::is_revision_planner);
    if !revising {
        return Ok(None);
    }
    let draft = revision::load_draft(&workspace.root, planner_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "This change is no longer waiting for review.".to_string())?;
    let mut workflow = draft.proposal.workflow;
    // A note may be about a substep the change takes out; name it as it stands today.
    let taken_out: Vec<Substep> = draft
        .proposal
        .verdicts
        .iter()
        .filter(|verdict| !verdict.verdict.stays())
        .filter_map(|verdict| {
            workspace
                .workflow
                .as_ref()?
                .proposal
                .substep(&verdict.substep)
        })
        .cloned()
        .collect();
    if !taken_out.is_empty() {
        workflow.major_steps.push(MajorStep {
            id: TAKEN_OUT.to_string(),
            title: "Taken out of the workflow".to_string(),
            summary: String::new(),
            substeps: taken_out,
        });
    }
    Ok(Some(workflow))
}

/// The group of substeps a change takes out, in the review and in notes.
const TAKEN_OUT: &str = "taken-out";

/// The proposed change, or `None` while the planner has not submitted one.
pub fn proposed_revision(
    snapshot: &Snapshot,
    planner_id: &str,
) -> Result<Option<ProposedRevision>, String> {
    let draft = revision::load_draft(&snapshot.root, planner_id).map_err(|err| err.to_string())?;
    let Some(draft) = draft else {
        return Ok(None);
    };
    let manifest = &snapshot.manifest;
    let problem = revision::validate(&draft.proposal, manifest)
        .err()
        .map(|err| super::sentence(&err));
    let diff = revision::diff(manifest, &snapshot.project, &draft.proposal);
    let workflow = &draft.proposal.workflow;
    Ok(Some(ProposedRevision {
        summary: draft.proposal.summary.clone(),
        draft: draft.revision.clone(),
        from_revision: manifest.revision,
        to_revision: manifest.revision + 1,
        plan: changed_plan(&draft),
        major_steps: major_steps(snapshot, workflow, &diff),
        counts: counts(&diff),
        rules: rules(&draft),
        obsolete_agents: obsolete_agents(snapshot, &diff),
        obsolete_runs: obsolete_runs(snapshot, &diff),
        held: snapshot.held,
        estimate: estimate(snapshot, workflow, &diff),
        problem,
    }))
}

fn changed_plan(draft: &RevisionDraft) -> ProposedPlan {
    let plain = Draft {
        proposal: draft.proposal.workflow.clone(),
        revision: draft.revision.clone(),
    };
    proposed_plan(&plain)
}

fn major_steps(
    snapshot: &Snapshot,
    workflow: &Proposal,
    diff: &RevisionDiff,
) -> Vec<RevisedMajorStep> {
    let mut steps: Vec<RevisedMajorStep> = workflow
        .major_steps
        .iter()
        .map(|major| RevisedMajorStep {
            id: major.id.clone(),
            title: major.title.clone(),
            substeps: major
                .substeps
                .iter()
                .filter_map(|substep| diff.entry(&substep.id))
                .map(|entry| revised(snapshot, workflow, diff, entry))
                .collect(),
        })
        .collect();
    let taken_out: Vec<RevisedSubstep> = diff
        .entries
        .iter()
        .filter(|entry| matches!(entry.change, ChangeKind::Replaced | ChangeKind::Removed))
        .map(|entry| revised(snapshot, workflow, diff, entry))
        .collect();
    if !taken_out.is_empty() {
        steps.push(RevisedMajorStep {
            id: TAKEN_OUT.to_string(),
            title: "Taken out of the workflow".to_string(),
            substeps: taken_out,
        });
    }
    steps
}

fn revised(
    snapshot: &Snapshot,
    workflow: &Proposal,
    diff: &RevisionDiff,
    entry: &DiffEntry,
) -> RevisedSubstep {
    let now = (entry.change != ChangeKind::New)
        .then(|| snapshot.statuses.get(&entry.substep))
        .flatten()
        .map(|status| status.label().to_string());
    RevisedSubstep {
        id: entry.substep.clone(),
        title: entry.title.clone(),
        change: entry.change.into(),
        change_label: change_label(entry.change).to_string(),
        reason: entry.reason.clone(),
        rewired: super::revision_rewired::rewiring(
            &snapshot.manifest.proposal,
            workflow,
            diff,
            entry,
        ),
        now,
        replaced_by: entry
            .replaced_by
            .iter()
            .map(|id| {
                workflow
                    .substep(id)
                    .map_or(id.clone(), |new| new.title.clone())
            })
            .collect(),
    }
}

pub fn change_label(change: ChangeKind) -> &'static str {
    match change {
        ChangeKind::Unchanged => "Unchanged",
        ChangeKind::Redo => "Redo",
        ChangeKind::Replaced => "Replaced",
        ChangeKind::New => "New",
        ChangeKind::Removed => "Removed",
        ChangeKind::OutOfDate => "Out of date",
    }
}

fn counts(diff: &RevisionDiff) -> ChangeCounts {
    let count = |change| diff.count(change) as u32;
    ChangeCounts {
        unchanged: count(ChangeKind::Unchanged),
        redo: count(ChangeKind::Redo),
        replaced: count(ChangeKind::Replaced),
        new: count(ChangeKind::New),
        removed: count(ChangeKind::Removed),
        out_of_date: count(ChangeKind::OutOfDate),
    }
}

fn rules(draft: &RevisionDraft) -> Vec<RuleEdit> {
    draft
        .proposal
        .rules
        .iter()
        .map(|rule| RuleEdit {
            file: rule.file.clone(),
            change: rule.change.clone(),
            text: rule.text.trim().to_string(),
        })
        .collect()
}

/// "2 h 10 min" for a number of minutes.
pub fn minutes_words(minutes: f64) -> String {
    duration(minutes.round().max(0.0) as u32)
}
