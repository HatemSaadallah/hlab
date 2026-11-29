//! Committing a substep's work on its own once it passes its independent check, and
//! pushing it, as `[git]` in Assay's project settings asks. A catch-up pass commits any
//! done substep whose commit was missed (the check finished while Assay was closed, or the
//! commit failed), so nothing depends on Assay seeing the moment a check passes. It also
//! commits substeps a workflow revision took out, each on its own. Assay's own records
//! are committed first on every pass, under the revision's name right after one was
//! approved.

use std::path::Path;

use rlab_core::git;
use rlab_core::project::{Project, decisions, plan as workflow_plan, settings};
use rlab_core::types::Status;

/// What a commit pass is asked to do.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Request {
    /// Substeps that just passed their check.
    pub passed: Vec<String>,
    /// Also look for done and dropped substeps whose commit was missed.
    pub catch_up: bool,
    /// The workflow revision just approved: Assay's records are committed in its name.
    pub approved_revision: Option<u32>,
}

/// What an automatic-commit pass will do, worked out without changing the repository.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommitPlan {
    /// Done substeps to commit, each on its own.
    pub tasks: Vec<String>,
    /// Substeps taken out of the workflow whose card or trace changed, each committed on
    /// its own.
    pub dropped: Vec<String>,
    /// Substeps that just passed their check, whose commits `auto_push` sends.
    pub push_for: Vec<String>,
    /// The workflow revision just approved.
    pub approved_revision: Option<u32>,
}

impl CommitPlan {
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty() && self.dropped.is_empty() && self.approved_revision.is_none()
    }
}

/// A commit or push that failed: what it was for, and why.
#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub what: String,
    pub error: String,
}

/// With `auto_commit`, the substeps that just passed their check and, on a catch-up
/// pass, every done or dropped substep whose files git has not seen in their final
/// state.
pub fn plan(root: &Path, request: &Request) -> rlab_core::Result<CommitPlan> {
    let settings = settings::load_git(root)?;
    if !settings.auto_commit || !git::is_repo(root) {
        return Ok(CommitPlan::default());
    }
    let mut tasks = request.passed.clone();
    let mut dropped = Vec::new();
    if request.catch_up {
        let missed = missed(root)?;
        for task in missed.done {
            if !tasks.contains(&task) {
                tasks.push(task);
            }
        }
        dropped = missed.dropped;
    }
    let push_for = if settings.auto_push {
        request.passed.clone()
    } else {
        Vec::new()
    };
    Ok(CommitPlan {
        tasks,
        dropped,
        push_for,
        approved_revision: request.approved_revision,
    })
}

/// Substeps whose commit was missed.
struct Missed {
    /// Done, with a card git has not seen in its final state.
    done: Vec<String>,
    /// Taken out of the workflow, with a card or trace git has not seen as it is.
    dropped: Vec<String>,
}

fn missed(root: &Path) -> rlab_core::Result<Missed> {
    let project = Project::load(root)?;
    let has_status = |task: &String, status: Status| {
        project
            .card(task)
            .is_some_and(|card| card.meta.status == status)
    };
    let cards = git::uncommitted_cards(root)?;
    let done = cards
        .iter()
        .filter(|task| has_status(task, Status::Done))
        .cloned()
        .collect();
    // A discarded planner is abandoned too, but it never was a substep of the workflow.
    let is_substep = |task: &String| {
        project
            .card(task)
            .is_some_and(|card| !workflow_plan::is_planner(card))
    };
    let mut dropped: Vec<String> = cards
        .into_iter()
        .chain(git::uncommitted_traces(root)?)
        .filter(|task| has_status(task, Status::Abandoned) && is_substep(task))
        .collect();
    dropped.sort();
    dropped.dedup();
    Ok(Missed { done, dropped })
}

/// Commit Assay's records, then each planned substep's own files, then push when asked.
/// Each step is recorded in the decision log; what failed is returned, and a failed
/// commit does not stop the others.
pub fn carry_out(root: &Path, plan: &CommitPlan) -> Vec<Failure> {
    // Read the cards again now, with the git slot held: a substep reopened since the plan
    // was made is no longer done, and committing it would present unchecked work as
    // having passed its independent check.
    let project = match Project::load(root) {
        Ok(project) => project,
        Err(err) => return vec![failure("finished substeps", &err)],
    };
    let has_status = |task: &String, status: Status| {
        project
            .card(task)
            .is_some_and(|card| card.meta.status == status)
    };
    let mut failures = Vec::new();
    if let Err(err) = commit_records(root, plan.approved_revision) {
        failures.push(failure("Assay's records", &err));
    }
    for task in plan
        .tasks
        .iter()
        .filter(|task| has_status(task, Status::Done))
    {
        if let Err(err) = commit_finished(root, task) {
            failures.push(failure(task, &err));
        }
    }
    let dropped = plan.dropped.iter();
    for task in dropped.filter(|task| has_status(task, Status::Abandoned)) {
        if let Err(err) = commit_dropped(root, task) {
            failures.push(failure(task, &err));
        }
    }
    let push_for: Vec<&String> = plan
        .push_for
        .iter()
        .filter(|task| has_status(task, Status::Done))
        .collect();
    failures.extend(push(root, &push_for));
    failures
}

fn failure(what: &str, err: &rlab_core::Error) -> Failure {
    Failure {
        what: what.to_string(),
        error: err.to_string(),
    }
}

/// Push the commits of the substeps that just passed, if there are any.
fn push(root: &Path, push_for: &[&String]) -> Option<Failure> {
    if push_for.is_empty() {
        return None;
    }
    let pushed = git::push(root).and_then(|_| {
        push_for
            .iter()
            .try_for_each(|task| decisions::event(root, Some(task), "Pushed the substep's commit"))
    });
    let err = pushed.err()?;
    let names: Vec<&str> = push_for.iter().map(|task| task.as_str()).collect();
    Some(failure(&names.join(", "), &err))
}

/// Commit every done substep whose card git has not seen in its final state, and every
/// dropped substep whose files changed, here and now. Returns the substeps committed.
pub fn catch_up(root: &Path) -> rlab_core::Result<Vec<String>> {
    let request = Request {
        catch_up: true,
        ..Request::default()
    };
    let plan = plan(root, &request)?;
    if plan.is_empty() {
        return Ok(Vec::new());
    }
    match carry_out(root, &plan).into_iter().next() {
        Some(failure) => Err(rlab_core::Error::Config(failure.error)),
        None => Ok(plan.tasks.into_iter().chain(plan.dropped).collect()),
    }
}

/// Commit Assay's own records, in the name of the revision just approved if there is one.
fn commit_records(root: &Path, approved_revision: Option<u32>) -> rlab_core::Result<()> {
    let hash = match approved_revision {
        Some(revision) => git::commit_approved_revision(root, revision)?,
        None => git::commit_records(root)?,
    };
    let Some(hash) = hash else {
        return Ok(());
    };
    let what = match approved_revision {
        Some(revision) => format!("Committed revision {revision} of the workflow as {hash}"),
        None => format!("Committed Assay's workflow and settings as {hash}"),
    };
    decisions::event(root, None, &what)
}

fn commit_finished(root: &Path, task: &str) -> rlab_core::Result<()> {
    let project = Project::load(root)?;
    let title = title_of(&project, task);
    let message = format!("Finish substep: {title}\n\nTask {task} passed its independent check.");
    let commit = git::commit_task(&project, task, &message)?;
    record(root, task, &commit, "Committed the substep's work as")
}

fn commit_dropped(root: &Path, task: &str) -> rlab_core::Result<()> {
    let project = Project::load(root)?;
    let title = title_of(&project, task);
    let message = format!("Drop substep: {title}\n\nTask {task} was taken out of the workflow.");
    let commit = git::commit_dropped_task(&project, task, &message)?;
    record(root, task, &commit, "Committed the dropped substep as")
}

fn title_of<'a>(project: &'a Project, task: &'a str) -> &'a str {
    project
        .card(task)
        .map_or(task, |card| card.meta.title.as_str())
}

/// Note the commit, and the files it left out, in the decision log.
fn record(
    root: &Path,
    task: &str,
    commit: &git::TaskCommit,
    committed_as: &str,
) -> rlab_core::Result<()> {
    if let Some(hash) = &commit.hash {
        decisions::event(root, Some(task), &format!("{committed_as} {hash}"))?;
    }
    if commit.left_out.is_empty() {
        return Ok(());
    }
    let limit_mb = git::LARGE_FILE_BYTES / (1024 * 1024);
    let weights = git::WEIGHT_EXTENSIONS.map(|extension| format!(".{extension}"));
    let what = format!(
        "Left {} file(s) out of the commit, model weights ({}) or files over {limit_mb} MB (add them to .gitignore or commit them yourself): {}",
        commit.left_out.len(),
        weights.join(", "),
        commit.left_out.join(", ")
    );
    decisions::event(root, Some(task), &what)
}

#[cfg(test)]
#[path = "autocommit_tests.rs"]
mod tests;
