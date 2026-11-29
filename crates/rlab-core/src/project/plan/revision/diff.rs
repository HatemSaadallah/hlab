//! What a revision does to every substep: the planner's verdicts, the new substeps, and
//! the substeps that become out of date because they built on one that is redone or
//! new. The review shows this diff and approval carries out exactly this diff.

use std::collections::{HashMap, HashSet};

use super::draft::{RevisionProposal, SubstepVerdict, new_substeps};
use crate::project::Project;
use crate::project::plan::proposal::Substep;
use crate::project::plan::store::WorkflowManifest;
use crate::project::trace::TraceKind;
use crate::types::{ChangeKind, Status, Verdict};

#[derive(Debug, Clone, PartialEq)]
pub struct DiffEntry {
    pub substep: String,
    pub title: String,
    /// The major step it is in (or was in, for one that is taken out).
    pub major: String,
    pub change: ChangeKind,
    /// The planner's reason, or what made it out of date.
    pub reason: String,
    /// Its task, for a substep the approved workflow has.
    pub task: Option<String>,
    pub status: Option<Status>,
    /// Its agent has worked on it, whatever its status says.
    pub started: bool,
    pub replaced_by: Vec<String>,
    /// For an out-of-date substep: the redone, new or out-of-date substeps it builds on.
    pub because_of: Vec<String>,
    /// Substeps it built on before the revision and no longer does. A kept substep that
    /// stops building on a redone one is not out of date, so the review must show this.
    pub dependencies_dropped: Vec<String>,
    /// Substeps it builds on only after the revision.
    pub dependencies_added: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RevisionDiff {
    /// The revised workflow's substeps in order, then the ones it takes out.
    pub entries: Vec<DiffEntry>,
}

impl RevisionDiff {
    pub fn entry(&self, substep: &str) -> Option<&DiffEntry> {
        self.entries.iter().find(|entry| entry.substep == substep)
    }

    pub fn with(&self, change: ChangeKind) -> impl Iterator<Item = &DiffEntry> {
        self.entries
            .iter()
            .filter(move |entry| entry.change == change)
    }

    pub fn count(&self, change: ChangeKind) -> usize {
        self.with(change).count()
    }

    /// Tasks whose current work the revision makes obsolete.
    pub fn superseded_tasks(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter(|entry| entry.change.supersedes_results())
            .filter_map(|entry| entry.task.as_deref())
    }
}

/// The diff of `proposal` against `manifest`, as the project stands now.
pub fn diff(
    manifest: &WorkflowManifest,
    project: &Project,
    proposal: &RevisionProposal,
) -> RevisionDiff {
    let verdicts: HashMap<&str, &SubstepVerdict> = proposal
        .verdicts
        .iter()
        .map(|verdict| (verdict.substep.as_str(), verdict))
        .collect();
    let new_ids = new_substeps(proposal, manifest);
    let mut entries = Vec::new();
    for (major, substep) in proposal.workflow.substeps() {
        let mut entry = unchanged(project, manifest, &major.id, substep);
        if let Some(before) = manifest.proposal.substep(&substep.id) {
            entry.dependencies_dropped = missing_from(&before.depends_on, &substep.depends_on);
            entry.dependencies_added = missing_from(&substep.depends_on, &before.depends_on);
        }
        match verdicts.get(substep.id.as_str()) {
            Some(verdict) if verdict.verdict == Verdict::Redo => {
                entry.change = ChangeKind::Redo;
                entry.reason = verdict.reason.clone();
            }
            Some(_) => {}
            None => {
                entry.change = ChangeKind::New;
                entry.reason = new_reason(manifest, proposal, &substep.id);
            }
        }
        entries.push(entry);
    }
    for (major, substep) in manifest.proposal.substeps() {
        let Some(verdict) = verdicts.get(substep.id.as_str()) else {
            continue;
        };
        let change = match verdict.verdict {
            Verdict::Replace => ChangeKind::Replaced,
            Verdict::Remove => ChangeKind::Removed,
            Verdict::Keep | Verdict::Redo => continue,
        };
        let mut entry = unchanged(project, manifest, &major.id, substep);
        entry.change = change;
        entry.reason = verdict.reason.clone();
        entry.replaced_by = verdict.replaced_by.clone();
        entries.push(entry);
    }
    mark_out_of_date(&mut entries, proposal, &new_ids);
    RevisionDiff { entries }
}

/// `substep` as it stands, before the revision says what happens to it.
fn unchanged(
    project: &Project,
    manifest: &WorkflowManifest,
    major: &str,
    substep: &Substep,
) -> DiffEntry {
    let task = manifest.task_of(&substep.id).map(str::to_string);
    let card = task.as_deref().and_then(|task| project.card(task));
    DiffEntry {
        substep: substep.id.clone(),
        title: substep.title.clone(),
        major: major.to_string(),
        change: ChangeKind::Unchanged,
        reason: String::new(),
        started: task
            .as_deref()
            .is_some_and(|task| has_started(project, task)),
        status: card.map(|card| card.meta.status),
        task,
        replaced_by: Vec::new(),
        because_of: Vec::new(),
        dependencies_dropped: Vec::new(),
        dependencies_added: Vec::new(),
    }
}

/// The ids in `these` that `other` lacks, in order.
fn missing_from(these: &[String], other: &[String]) -> Vec<String> {
    these
        .iter()
        .filter(|id| !other.contains(id))
        .cloned()
        .collect()
}

/// Why a new substep is there: the substep it replaces, or its own summary.
fn new_reason(manifest: &WorkflowManifest, proposal: &RevisionProposal, id: &str) -> String {
    let replaced: Vec<&SubstepVerdict> = proposal
        .verdicts
        .iter()
        .filter(|verdict| verdict.replaced_by.iter().any(|new| new == id))
        .collect();
    if replaced.is_empty() {
        return proposal
            .workflow
            .substep(id)
            .map(|substep| substep.summary.clone())
            .unwrap_or_default();
    }
    let titles: Vec<String> = replaced
        .iter()
        .map(|verdict| {
            let title = manifest
                .proposal
                .substep(&verdict.substep)
                .map_or(verdict.substep.as_str(), |old| old.title.as_str());
            format!("“{title}”")
        })
        .collect();
    format!("Replaces {}", titles.join(", "))
}

/// Whether the task's agent ever worked on it. Approval writes only "step entered", and
/// substeps keep the `plan` status while their agent works, so the trace decides.
pub fn has_started(project: &Project, task: &str) -> bool {
    let busy = project
        .card(task)
        .is_some_and(|card| !matches!(card.meta.status, Status::Plan | Status::Abandoned));
    busy || project.trace(task).is_ok_and(|trace| {
        trace
            .iter()
            .any(|event| !matches!(event.kind, TraceKind::StepEntered))
    })
}

/// A kept substep that has started and builds on a redone, new or out-of-date one is
/// out of date: it must rerun once that has passed. Repeats until nothing changes, so
/// the whole chain downstream is marked.
fn mark_out_of_date(
    entries: &mut [DiffEntry],
    proposal: &RevisionProposal,
    new_ids: &HashSet<String>,
) {
    loop {
        let changed: HashSet<String> = entries
            .iter()
            .filter(|entry| {
                matches!(entry.change, ChangeKind::Redo | ChangeKind::OutOfDate)
                    || new_ids.contains(&entry.substep)
            })
            .map(|entry| entry.substep.clone())
            .collect();
        let mut marked = false;
        for entry in entries.iter_mut() {
            if entry.change != ChangeKind::Unchanged || !entry.started {
                continue;
            }
            let Some(substep) = proposal.workflow.substep(&entry.substep) else {
                continue;
            };
            let because: Vec<String> = substep
                .depends_on
                .iter()
                .filter(|dep| changed.contains(*dep))
                .cloned()
                .collect();
            if because.is_empty() {
                continue;
            }
            entry.reason = out_of_date_reason(proposal, &because);
            entry.because_of = because;
            entry.change = ChangeKind::OutOfDate;
            marked = true;
        }
        if !marked {
            return;
        }
    }
}

fn out_of_date_reason(proposal: &RevisionProposal, because: &[String]) -> String {
    let titles: Vec<String> = because
        .iter()
        .map(|id| {
            let title = proposal
                .workflow
                .substep(id)
                .map_or(id.as_str(), |substep| substep.title.as_str());
            format!("“{title}”")
        })
        .collect();
    format!(
        "Built on {}, which change{}; it reruns after {} passed",
        titles.join(", "),
        if titles.len() == 1 { "s" } else { "" },
        if titles.len() == 1 {
            "that has"
        } else {
            "they have"
        }
    )
}
