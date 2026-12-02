//! Asking for a change to the approved workflow: a revision planner is started with the
//! request, reads where every substep stands, and submits a revision draft.

use std::fmt::Write as _;
use std::path::Path;

use super::draft::{self, RevisionProposal};
use super::is_revision_planner;
use crate::error::{Error, Result};
use crate::project::Project;
use crate::project::card::Card;
use crate::project::decisions::{self, Author, Entry};
use crate::project::plan::planning::{active_planner, create_planner};
use crate::project::plan::store::{self, WorkflowManifest};
use crate::types::{ChangeKind, Status, Verdict};
use crate::util::text::first_line_title;

/// Start a planner that drafts a change to the approved workflow from `request`.
/// `author` is who asked: the researcher, or the lead passing on their request.
pub fn start_revision(root: &Path, request: &str, author: Author) -> Result<Card> {
    if request.trim().is_empty() {
        return Err(Error::Config(
            "say what should change in the workflow".to_string(),
        ));
    }
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let project = Project::load(root)?;
    let manifest = store::load_manifest(root)?.ok_or_else(|| {
        Error::Config("there is no approved workflow to change; plan one first".to_string())
    })?;
    if let Some(planner) = active_planner(&project) {
        let what = if is_revision_planner(planner) {
            "a change to the workflow is already being drafted"
        } else {
            "a plan is already being drafted"
        };
        return Err(Error::Config(format!(
            "{what} (“{}”); approve or discard it first",
            planner.meta.title
        )));
    }
    let title = format!("Change: {}", first_line_title(request, 72, "the workflow"));
    let card = create_planner(&project, &title, request, Some(&manifest.id))?;
    let what = format!(
        "Asked to change the workflow “{}” (revision {}): {}",
        manifest.proposal.title,
        manifest.revision,
        request.trim()
    );
    decisions::record(
        root,
        &Entry {
            author,
            task: Some(&card.meta.id),
            what: &what,
            why: None,
        },
    )?;
    Ok(card)
}

/// Save the revision planner's draft. Returns its revision (a hash) for the review.
pub fn propose_revision(
    root: &Path,
    planner_id: &str,
    proposal: &RevisionProposal,
) -> Result<String> {
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let project = Project::load(root)?;
    let card = project
        .card(planner_id)
        .ok_or_else(|| Error::UnknownCard(planner_id.to_string()))?;
    if !is_revision_planner(card) || card.meta.status == Status::Abandoned {
        return Err(Error::Config(
            "only a planner drafting a change to the workflow can submit a revision".to_string(),
        ));
    }
    let manifest = revised_manifest(root, card)?;
    let revision = draft::save_draft(root, planner_id, &manifest, proposal)?;
    let count = |verdict: Verdict| {
        proposal
            .verdicts
            .iter()
            .filter(|given| given.verdict == verdict)
            .count()
    };
    let what = format!(
        "The planner proposed a change to “{}”: {} redone, {} replaced, {} removed, {} new (draft {revision})",
        manifest.proposal.title,
        count(Verdict::Redo),
        count(Verdict::Replace),
        count(Verdict::Remove),
        draft::new_substeps(proposal, &manifest).len()
    );
    decisions::event(root, Some(planner_id), &what)?;
    Ok(revision)
}

/// The approved workflow a revision planner was started for, refused when it is no
/// longer the approved one.
pub(super) fn revised_manifest(root: &Path, planner: &Card) -> Result<WorkflowManifest> {
    let manifest = store::load_manifest(root)?
        .ok_or_else(|| Error::Config("there is no approved workflow to change".to_string()))?;
    if planner.meta.parent.as_deref() != Some(manifest.id.as_str()) {
        return Err(Error::Config(
            "this change was drafted for a workflow that is no longer the approved one; discard it"
                .to_string(),
        ));
    }
    Ok(manifest)
}

/// Where the approved workflow stands, for the revision planner to read: every substep
/// with its status, whether it passed its independent check, its outputs and task.
pub fn context(root: &Path) -> Result<String> {
    let project = Project::load(root)?;
    let manifest = store::load_manifest(root)?
        .ok_or_else(|| Error::Config("there is no approved workflow to change".to_string()))?;
    let done = manifest.completed(&project).len();
    let mut out = format!(
        "Workflow “{}”, revision {}. {done} of {} substeps done.\n{}\n",
        manifest.proposal.title,
        manifest.revision,
        manifest.tasks.len(),
        manifest.proposal.summary.trim()
    );
    for major in &manifest.proposal.major_steps {
        let _ = write!(out, "\n### Major step `{}`: {}\n", major.id, major.title);
        for substep in &major.substeps {
            out.push_str(&substep_context(root, &project, &manifest, &substep.id)?);
        }
    }
    if !manifest.retired.is_empty() {
        out.push_str("\n### Taken out by earlier revisions (their ids cannot be reused)\n");
        for old in &manifest.retired {
            let _ = writeln!(
                out,
                "- `{}` {} ({} in revision {}: {})",
                old.substep,
                old.title,
                old.verdict.name(),
                old.revision,
                old.reason
            );
        }
    }
    Ok(out)
}

fn substep_context(
    root: &Path,
    project: &Project,
    manifest: &WorkflowManifest,
    id: &str,
) -> Result<String> {
    let Some(substep) = manifest.proposal.substep(id) else {
        return Ok(String::new());
    };
    let task = manifest.task_of(id).unwrap_or_default();
    let status = project
        .card(task)
        .map_or("missing", |card| status_words(card.meta.status));
    let mut out = format!(
        "- `{id}` {} [{}] — {status}; task `{task}`\n",
        substep.title,
        substep.kind.name()
    );
    if !substep.depends_on.is_empty() {
        let _ = writeln!(out, "  depends on: {}", substep.depends_on.join(", "));
    }
    let outputs: Vec<String> = substep
        .produces
        .iter()
        .map(|path| path.replace("{id}", task))
        .collect();
    if !outputs.is_empty() {
        let _ = writeln!(out, "  outputs: {}", outputs.join(", "));
    }
    if let Some(record) = crate::checker::latest_record(root, task)? {
        let verdict = if record.passed { "passed" } else { "failed" };
        let _ = writeln!(
            out,
            "  latest independent check: {verdict}: {}",
            record.summary()
        );
    }
    if let Some(change) = manifest.changes.get(id) {
        let what = match change.change {
            ChangeKind::Redo => "redone",
            ChangeKind::OutOfDate => "made out of date",
            ChangeKind::New => "added",
            _ => "changed",
        };
        let _ = writeln!(
            out,
            "  {what} in revision {}: {}",
            change.revision, change.note
        );
    }
    if !substep.summary.trim().is_empty() {
        let _ = writeln!(out, "  summary: {}", substep.summary.trim());
    }
    Ok(out)
}

fn status_words(status: Status) -> &'static str {
    match status {
        Status::Plan => "not started, or in progress",
        Status::Implement => "in progress",
        Status::Check => "being checked",
        Status::Done => "done (passed its independent check)",
        Status::Stale => "out of date, waiting to rerun",
        Status::Blocked => "blocked",
        Status::NeedsYou => "waiting for the researcher",
        Status::Abandoned => "abandoned",
    }
}
