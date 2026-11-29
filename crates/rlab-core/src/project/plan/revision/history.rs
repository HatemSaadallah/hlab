//! What approving a revision leaves behind: the old manifest and the change in
//! `.rlab/workflow-history/`, rule file additions, and decision-log entries.

use std::path::Path;

use serde::Serialize;

use super::diff::RevisionDiff;
use super::draft::{self, RevisionDraft, RuleChange};
use crate::error::{Error, Result};
use crate::project::card::Card;
use crate::project::decisions;
use crate::project::layout;
use crate::project::plan::store::WorkflowManifest;
use crate::project::plan::transaction::Transaction;
use crate::types::ChangeKind;

pub(super) fn add_rule(
    root: &Path,
    rule: &RuleChange,
    transaction: &mut Transaction,
) -> Result<()> {
    let path = root.join(&rule.file);
    let starts_on_new_line = crate::util::fs::read_optional(&path)?
        .is_none_or(|text| text.is_empty() || text.ends_with('\n'));
    let lead = if starts_on_new_line { "\n" } else { "\n\n" };
    transaction.append(&path, &format!("{lead}{}\n", rule.text.trim()))
}

/// What the change record in the history holds: the request and the approved draft.
#[derive(Serialize)]
struct ChangeFile<'a> {
    request: &'a str,
    approved_draft: &'a str,
    from_revision: u32,
    change: &'a draft::RevisionProposal,
}

/// Keep the manifest being replaced, and what replaced it, in the committed history.
pub(super) fn archive(
    root: &Path,
    planner: &Card,
    before: &WorkflowManifest,
    draft: &RevisionDraft,
    transaction: &mut Transaction,
) -> Result<()> {
    let dir = layout::workflow_history_dir(root);
    let old = dir.join(format!("{}-r{}.json", before.id, before.revision));
    let change = dir.join(format!(
        "{}-r{}-change.json",
        before.id,
        before.revision + 1
    ));
    transaction.create(&old, &pretty(before, &old)?)?;
    let record = ChangeFile {
        request: planner.body.trim(),
        approved_draft: &draft.revision,
        from_revision: before.revision,
        change: &draft.proposal,
    };
    transaction.create(&change, &pretty(&record, &change)?)
}

fn pretty(value: &impl Serialize, path: &Path) -> Result<String> {
    serde_json::to_string_pretty(value).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })
}

pub(super) fn record_decisions(
    root: &Path,
    revised: &WorkflowManifest,
    draft: &RevisionDraft,
    diff: &RevisionDiff,
) -> Result<()> {
    let what = format!(
        "Approved revision {} of the workflow “{}” (draft {}): {} redone, {} replaced, {} removed, {} new, {} out of date. {}",
        revised.revision,
        revised.proposal.title,
        draft.revision,
        diff.count(ChangeKind::Redo),
        diff.count(ChangeKind::Replaced),
        diff.count(ChangeKind::Removed),
        diff.count(ChangeKind::New),
        diff.count(ChangeKind::OutOfDate),
        draft.proposal.summary.trim()
    );
    decisions::by_researcher(root, None, &what)?;
    for entry in &diff.entries {
        let verb = match entry.change {
            ChangeKind::Unchanged => continue,
            ChangeKind::Redo => "redo",
            ChangeKind::Replaced => "replaced",
            ChangeKind::Removed => "removed",
            ChangeKind::New => "new",
            ChangeKind::OutOfDate => "out of date",
        };
        let task = entry
            .task
            .as_deref()
            .or_else(|| revised.task_of(&entry.substep));
        let what = format!(
            "Revision {}: {verb}: {}: {}",
            revised.revision, entry.title, entry.reason
        );
        decisions::event(root, task, &what)?;
    }
    for rule in &draft.proposal.rules {
        let what = format!(
            "Revision {} changed {}: {}",
            revised.revision, rule.file, rule.change
        );
        decisions::event(root, None, &what)?;
    }
    Ok(())
}
