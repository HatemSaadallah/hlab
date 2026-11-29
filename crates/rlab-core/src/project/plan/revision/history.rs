//! What approving a revision leaves behind: the old manifest and the change in
//! `.rlab/workflow-history/`, rule file additions, and decision-log entries.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::diff::RevisionDiff;
use super::draft::{self, RevisionDraft, RuleChange};
use crate::error::{Error, Result};
use crate::project::card::Card;
use crate::project::decisions::{self, Author, Entry};
use crate::project::layout;
use crate::project::plan::store::WorkflowManifest;
use crate::project::plan::transaction::Transaction;
use crate::types::ChangeKind;

pub(super) fn add_rule(
    root: &Path,
    rule: &RuleChange,
    transaction: &mut Transaction,
) -> Result<()> {
    refuse_links(root, &rule.file)?;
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

/// A rule file must really be inside the project: no folder on the way to it, and not
/// the file itself, may be a symbolic link that leads elsewhere.
fn refuse_links(root: &Path, relative: &str) -> Result<()> {
    let mut path = root.to_path_buf();
    for part in Path::new(relative).components() {
        path.push(part);
        let linked =
            std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink());
        if linked {
            return Err(Error::Config(format!(
                "rule change `{relative}` goes through a symbolic link, so it might write outside the project"
            )));
        }
    }
    Ok(())
}

/// The change record as read back: only the approved change matters here.
#[derive(Deserialize)]
struct StoredChange {
    change: draft::RevisionProposal,
}

/// The rule files approved revisions added to, as their change records in the history
/// name them, sorted and without repeats.
pub fn rule_files(root: &Path) -> Result<Vec<String>> {
    let dir = layout::workflow_history_dir(root);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(&dir)(err)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.map_err(Error::io(&dir))?.path();
        let is_change = path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with("-change.json"));
        if !is_change {
            continue;
        }
        if let Some(stored) = crate::util::fs::read_json::<StoredChange>(&path)? {
            files.extend(stored.change.rules.into_iter().map(|rule| rule.file));
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn pretty(value: &impl Serialize, path: &Path) -> Result<String> {
    serde_json::to_string_pretty(value).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })
}

/// The decision-log entries, written as part of the approval so that a log that cannot
/// be written undoes the approval instead of leaving it half recorded.
pub(super) fn record_decisions(
    root: &Path,
    revised: &WorkflowManifest,
    draft: &RevisionDraft,
    diff: &RevisionDiff,
    transaction: &mut Transaction,
) -> Result<()> {
    let lines = decision_lines(revised, draft, diff);
    let entries: Vec<Entry> = lines
        .iter()
        .map(|(author, task, what)| Entry {
            author: *author,
            task: task.as_deref(),
            what,
            why: None,
        })
        .collect();
    let text = decisions::pending_text(root, &entries)?;
    transaction.append(&decisions::path(root), &text)
}

/// Who, about which task, and what: the summary, then one line per changed substep and
/// rule file.
fn decision_lines(
    revised: &WorkflowManifest,
    draft: &RevisionDraft,
    diff: &RevisionDiff,
) -> Vec<(Author, Option<String>, String)> {
    let summary = format!(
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
    let mut lines = vec![(Author::Researcher, None, summary)];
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
            .or_else(|| revised.task_of(&entry.substep))
            .map(str::to_string);
        let what = format!(
            "Revision {}: {verb}: {}: {}",
            revised.revision, entry.title, entry.reason
        );
        lines.push((Author::Rlab, task, what));
    }
    for rule in &draft.proposal.rules {
        let what = format!(
            "Revision {} changed {}: {}",
            revised.revision, rule.file, rule.change
        );
        lines.push((Author::Rlab, None, what));
    }
    lines
}
