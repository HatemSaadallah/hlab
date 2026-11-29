//! Approving a reviewed revision, under the project lock as one transaction: the old
//! manifest goes to `.rlab/workflow-history/`, redone substeps go back to work with their
//! note, replaced and removed ones are marked abandoned, new ones get tasks, out-of-date
//! ones wait to rerun, rule files get their additions, and the manifest gets the next
//! revision number. On any failure every change is undone.

use std::collections::BTreeMap;
use std::path::Path;

use super::diff::{self, DiffEntry, RevisionDiff};
use super::draft::{self, RevisionDraft};
use super::history::{add_rule, archive, record_decisions};
use super::is_revision_planner;
use super::start::revised_manifest;
use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::Card;
use crate::project::plan::approve::{
    allocate_task_ids, card_path, create_task, retire_planner, write_manifest,
};
use crate::project::plan::generate::{self, TaskContext, WORK_STEP};
use crate::project::plan::proposal::{MajorStep, Substep};
use crate::project::plan::store::{ChangeRecord, RetiredSubstep, WorkflowManifest};
use crate::project::plan::transaction::Transaction;
use crate::project::trace::{Role, TraceEvent, TraceKind};
use crate::types::{ChangeKind, Gate, GateState, Status, Verdict};

/// What approval did, for the studio to bring agents up to date.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedRevision {
    pub manifest: WorkflowManifest,
    pub diff: RevisionDiff,
    /// Redone tasks whose prerequisites have passed, with the note for their agent.
    pub redo_now: Vec<(String, String)>,
    /// Tasks taken out of the workflow: their agents stop.
    pub retired: Vec<String>,
}

/// Approve the revision planner's draft, if it is still the `reviewed` one.
pub fn approve_revision(root: &Path, planner_id: &str, reviewed: &str) -> Result<AppliedRevision> {
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let project = Project::load(root)?;
    let planner = project
        .card(planner_id)
        .ok_or_else(|| Error::UnknownCard(planner_id.to_string()))?;
    if !is_revision_planner(planner) || planner.meta.status == Status::Abandoned {
        return Err(Error::Config(format!(
            "`{planner_id}` is not a change awaiting approval"
        )));
    }
    let before = revised_manifest(root, planner)?;
    let draft = reviewed_draft(root, planner_id, reviewed, &before)?;
    let diff = diff::diff(&before, &project, &draft.proposal);
    let revised = revised(&project, &before, &draft, &diff);
    let approval = Approval {
        root,
        project: &project,
        planner,
        before: &before,
        revised: &revised,
        draft: &draft,
        diff: &diff,
    };
    let mut transaction = Transaction::default();
    let redo_now = match approval.apply(&mut transaction) {
        Ok(redo_now) => redo_now,
        Err(cause) => return Err(transaction.roll_back(cause)),
    };
    let retired = diff
        .entries
        .iter()
        .filter(|entry| matches!(entry.change, ChangeKind::Replaced | ChangeKind::Removed))
        .filter_map(|entry| entry.task.clone())
        .collect();
    Ok(AppliedRevision {
        manifest: revised,
        diff,
        redo_now,
        retired,
    })
}

/// The draft, refused when it is not the one reviewed or was drafted against an older
/// workflow.
fn reviewed_draft(
    root: &Path,
    planner_id: &str,
    reviewed: &str,
    before: &WorkflowManifest,
) -> Result<RevisionDraft> {
    let draft = draft::load_draft(root, planner_id)?
        .ok_or_else(|| Error::Config("the planner has not proposed a change yet".to_string()))?;
    if draft.revision != reviewed {
        return Err(Error::Config(
            "the change was revised after you reviewed it; review the new version before approving"
                .to_string(),
        ));
    }
    if draft.base_revision != before.revision || draft.workflow_id != before.id {
        return Err(Error::Config(
            "the workflow changed after this change was drafted; ask the planner to draft it again"
                .to_string(),
        ));
    }
    draft::validate(&draft.proposal, before)?;
    Ok(draft)
}

/// The manifest after the revision: the next revision number, a task for every new
/// substep, retired substeps recorded, and this revision's change to each substep.
fn revised(
    project: &Project,
    manifest: &WorkflowManifest,
    draft: &RevisionDraft,
    diff: &RevisionDiff,
) -> WorkflowManifest {
    let workflow = &draft.proposal.workflow;
    let revision = manifest.revision + 1;
    let new_substeps = workflow
        .substeps()
        .filter(|(_, substep)| is_change(diff, &substep.id, ChangeKind::New));
    let mut tasks = allocate_task_ids(project, workflow, new_substeps);
    for (id, task) in &manifest.tasks {
        if workflow.substep(id).is_some() {
            tasks.insert(id.clone(), task.clone());
        }
    }
    let mut retired = manifest.retired.clone();
    for entry in &diff.entries {
        let verdict = match entry.change {
            ChangeKind::Replaced => Verdict::Replace,
            ChangeKind::Removed => Verdict::Remove,
            _ => continue,
        };
        retired.push(RetiredSubstep {
            substep: entry.substep.clone(),
            title: entry.title.clone(),
            task: entry.task.clone().unwrap_or_default(),
            revision,
            verdict,
            reason: entry.reason.clone(),
            replaced_by: entry.replaced_by.clone(),
        });
    }
    let mut changes: BTreeMap<String, ChangeRecord> = manifest.changes.clone();
    changes.retain(|id, _| workflow.substep(id).is_some());
    for entry in &diff.entries {
        if matches!(
            entry.change,
            ChangeKind::Redo | ChangeKind::New | ChangeKind::OutOfDate
        ) {
            let record = ChangeRecord {
                revision,
                change: entry.change,
                note: entry.reason.clone(),
            };
            changes.insert(entry.substep.clone(), record);
        }
    }
    WorkflowManifest {
        id: manifest.id.clone(),
        prompt: manifest.prompt.clone(),
        proposal: workflow.clone(),
        tasks,
        revision,
        retired,
        changes,
    }
}

fn is_change(diff: &RevisionDiff, substep: &str, change: ChangeKind) -> bool {
    diff.entry(substep)
        .is_some_and(|entry| entry.change == change)
}

/// Everything one approval works from.
struct Approval<'a> {
    root: &'a Path,
    project: &'a Project,
    planner: &'a Card,
    before: &'a WorkflowManifest,
    revised: &'a WorkflowManifest,
    draft: &'a RevisionDraft,
    diff: &'a RevisionDiff,
}

impl Approval<'_> {
    /// Every file change; returns the redone tasks whose agents get their note now.
    fn apply(&self, transaction: &mut Transaction) -> Result<Vec<(String, String)>> {
        archive(
            self.root,
            self.planner,
            self.before,
            self.draft,
            transaction,
        )?;
        let redo_now = self.change_substeps(transaction)?;
        for entry in &self.diff.entries {
            if let (ChangeKind::Replaced | ChangeKind::Removed, Some(task)) =
                (entry.change, &entry.task)
            {
                let note = format!(
                    "Revision {}: taken out: {}",
                    self.revised.revision, entry.reason
                );
                mark(self.project, task, Status::Abandoned, &note, transaction)?;
            }
        }
        for rule in &self.draft.proposal.rules {
            add_rule(self.root, rule, transaction)?;
        }
        let planner = &self.planner.meta.id;
        let draft_path = draft::draft_path(self.root, planner);
        retire_planner(
            self.root,
            self.project,
            planner,
            &self.revised.id,
            &draft_path,
            transaction,
        )?;
        record_decisions(self.root, self.revised, self.draft, self.diff, transaction)?;
        write_manifest(self.root, self.revised, transaction)?;
        Ok(redo_now)
    }

    /// New substeps get tasks, redone ones their new definition, out-of-date ones wait.
    fn change_substeps(&self, transaction: &mut Transaction) -> Result<Vec<(String, String)>> {
        let revised = self.revised;
        let context = TaskContext {
            workflow_id: &revised.id,
            prompt: &revised.prompt,
            proposal: &revised.proposal,
            tasks: &revised.tasks,
        };
        let mut redo_now = Vec::new();
        for (major, substep) in revised.proposal.substeps() {
            let Some(entry) = self.diff.entry(&substep.id) else {
                continue;
            };
            let task = &revised.tasks[&substep.id];
            let note = format!("Revision {}: {}", revised.revision, entry.reason);
            match entry.change {
                ChangeKind::New => {
                    create_task(self.project, &context, major, substep, transaction)?
                }
                ChangeKind::Redo => {
                    let ready = prerequisites_passed(self.project, revised, self.diff, substep);
                    let status = redo_status(entry, ready);
                    let rewrite = Rewrite {
                        major,
                        substep,
                        status,
                        note: &note,
                    };
                    rewrite_task(self.project, &context, &rewrite, transaction)?;
                    if status == Status::Implement {
                        redo_now.push((task.clone(), entry.reason.clone()));
                    }
                }
                ChangeKind::OutOfDate => {
                    mark(self.project, task, Status::Stale, &note, transaction)?
                }
                _ => {}
            }
            let moved = self
                .before
                .proposal
                .substep(&substep.id)
                .is_some_and(|old| old.depends_on != substep.depends_on);
            if moved && matches!(entry.change, ChangeKind::Unchanged | ChangeKind::OutOfDate) {
                refresh_body(self.project, &context, major, substep, transaction)?;
            }
        }
        Ok(redo_now)
    }
}

/// A redone substep's new definition and where it goes.
#[derive(Clone, Copy)]
struct Rewrite<'a> {
    major: &'a MajorStep,
    substep: &'a Substep,
    status: Status,
    note: &'a str,
}

/// A redone substep's agent starts on the change at once when everything it needs has
/// passed; one that never started simply starts fresh from its new definition; any
/// other waits, out of date, for its prerequisites.
fn redo_status(entry: &DiffEntry, ready: bool) -> Status {
    match (entry.started, ready) {
        (false, _) => Status::Plan,
        (true, true) => Status::Implement,
        (true, false) => Status::Stale,
    }
}

/// Every prerequisite is done and the revision leaves it as it is.
fn prerequisites_passed(
    project: &Project,
    revised: &WorkflowManifest,
    diff: &RevisionDiff,
    substep: &Substep,
) -> bool {
    substep.depends_on.iter().all(|dep| {
        let done = revised
            .task_of(dep)
            .and_then(|task| project.card(task))
            .is_some_and(|card| card.meta.status == Status::Done);
        done && is_change(diff, dep, ChangeKind::Unchanged)
    })
}

/// A redone substep gets its new definition (playbook, title, request), goes back to
/// its work step and loses its old pass: it is checked again.
fn rewrite_task(
    project: &Project,
    context: &TaskContext,
    rewrite: &Rewrite,
    transaction: &mut Transaction,
) -> Result<()> {
    let Rewrite {
        major,
        substep,
        status,
        note,
    } = *rewrite;
    let task = &context.tasks[&substep.id];
    let playbook = generate::task_playbook(task, major, substep);
    let text = toml::to_string_pretty(&playbook).map_err(|err| Error::Config(err.to_string()))?;
    let path = crate::project::playbook::generated_path(&project.research_dir(), &playbook.id);
    transaction.replace(&path, text.as_bytes())?;
    let fresh = generate::task_card(context, task, &playbook, major, substep);
    let mut card = current_card(project, task)?;
    card.meta.title = fresh.meta.title;
    card.meta.playbook = playbook.id;
    card.meta.step = WORK_STEP.to_string();
    card.meta.status = status;
    card.meta.gates.insert(Gate::G4, GateState::Pending);
    card.meta.bound_hash = None;
    card.body = fresh.body;
    transaction.replace(&card_path(project, task), card.render()?.as_bytes())?;
    let events = [
        note_event(task, note),
        TraceEvent::now(task, WORK_STEP, TraceKind::StepEntered),
    ];
    transaction.append_events(&project.trace_path(task), &events)
}

/// The card's request names its prerequisites' tasks; it is rewritten when they moved.
fn refresh_body(
    project: &Project,
    context: &TaskContext,
    major: &MajorStep,
    substep: &Substep,
    transaction: &mut Transaction,
) -> Result<()> {
    let task = &context.tasks[&substep.id];
    let playbook = generate::task_playbook(task, major, substep);
    let path = card_path(project, task);
    // Read from disk: an out-of-date card was already rewritten in this transaction.
    let mut card = Card::load(&path)?;
    card.body = generate::task_card(context, task, &playbook, major, substep).body;
    transaction.replace(&path, card.render()?.as_bytes())
}

fn mark(
    project: &Project,
    task: &str,
    status: Status,
    note: &str,
    transaction: &mut Transaction,
) -> Result<()> {
    let mut card = current_card(project, task)?;
    card.meta.status = status;
    transaction.replace(&card_path(project, task), card.render()?.as_bytes())?;
    transaction.append_events(&project.trace_path(task), &[note_event(task, note)])
}

fn current_card(project: &Project, task: &str) -> Result<Card> {
    project
        .card(task)
        .cloned()
        .ok_or_else(|| Error::UnknownCard(task.to_string()))
}

fn note_event(task: &str, note: &str) -> TraceEvent {
    let kind = TraceKind::Message {
        session: String::new(),
        uuid: String::new(),
        role: Role::User,
        summary: note.to_string(),
        text: None,
    };
    TraceEvent::now(task, WORK_STEP, kind)
}
