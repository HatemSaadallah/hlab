//! Automatic milestone commits, as `[git]` in Assay's project settings asks.
//!
//! Within an approved workflow, Assay commits only when an entire **major step** finishes
//! (every substep in that major step has passed its independent check), creating one clean
//! commit per completed major step containing only real code, notebook, and research
//! outputs (never `.rlab/` internal metadata or raw `research/experiments/*/runs/` logs).
//! For standalone tasks outside a workflow, each task commits once it passes its check.
//! Workflow revisions, dropped substeps, and `.rlab/` record updates never pile up as
//! standalone commits.

use std::collections::HashSet;
use std::path::Path;

use rlab_core::git;
use rlab_core::project::{Project, decisions, plan as workflow_plan, settings};
use rlab_core::types::Status;

/// What a commit pass is asked to do.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Request {
    /// Substeps or standalone tasks that just passed their check.
    pub passed: Vec<String>,
    /// Also look for completed major steps (or standalone done tasks) whose outputs have
    /// uncommitted git changes.
    pub catch_up: bool,
    /// Kept for callers that notify on workflow approval; revisions no longer create
    /// standalone record commits.
    pub approved_revision: Option<u32>,
}

/// One milestone commit: either a completed workflow major step or a standalone done task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone {
    /// Commit subject line (e.g. `Finish step: Implement LPL`).
    pub title: String,
    /// Task IDs whose outputs are bundled into this commit (all must still be `Status::Done`).
    pub tasks: Vec<String>,
    /// Whether `auto_push` should push after this milestone commits.
    pub push: bool,
}

/// What an automatic-commit pass will do, worked out without changing the repository.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommitPlan {
    pub milestones: Vec<Milestone>,
}

impl CommitPlan {
    pub fn is_empty(&self) -> bool {
        self.milestones.is_empty()
    }
}

/// A commit or push that failed: what it was for, and why.
#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub what: String,
    pub error: String,
}

/// Whether any of `paths` besides the shared decision log have uncommitted changes.
/// Recording a commit in `research/decision-log.md` must never re-trigger another commit.
fn has_uncommitted_work(root: &Path, paths: &[String]) -> rlab_core::Result<bool> {
    let work: Vec<String> = paths
        .iter()
        .filter(|path| path.as_str() != "research/decision-log.md")
        .cloned()
        .collect();
    git::has_uncommitted_paths(root, &work)
}
/// With `auto_commit`, plan one commit per completed major step (or standalone done task)
/// that just finished or, on a catch-up pass, still has uncommitted outputs in git.
pub fn plan(root: &Path, request: &Request) -> rlab_core::Result<CommitPlan> {
    let settings = settings::load_git(root)?;
    if !settings.auto_commit || !git::is_repo(root) {
        return Ok(CommitPlan::default());
    }
    let project = Project::load(root)?;
    let manifest = workflow_plan::load_manifest(root)?;
    let passed_set: HashSet<&str> = request.passed.iter().map(String::as_str).collect();
    let is_done = |task_id: &str| {
        project
            .card(task_id)
            .is_some_and(|card| card.meta.status == Status::Done)
    };
    let mut milestones = Vec::new();
    let mut workflow_tasks: HashSet<String> = HashSet::new();

    if let Some(manifest) = &manifest {
        workflow_tasks.extend(manifest.tasks.values().cloned());
        for major in &manifest.proposal.major_steps {
            if major.substeps.is_empty() {
                continue;
            }
            let task_ids: Option<Vec<String>> = major
                .substeps
                .iter()
                .map(|substep| manifest.task_of(&substep.id).map(str::to_string))
                .collect();
            let Some(task_ids) = task_ids else {
                continue;
            };
            if !task_ids.iter().all(|id| is_done(id)) {
                continue;
            }
            let just_passed = task_ids.iter().any(|id| passed_set.contains(id.as_str()));
            let should_commit = if just_passed {
                true
            } else if request.catch_up {
                let paths = git::tasks_paths(&project, &task_ids)?;
                has_uncommitted_work(root, &paths)?
            } else {
                false
            };
            if should_commit {
                milestones.push(Milestone {
                    title: format!("Finish step: {}", major.title),
                    tasks: task_ids,
                    push: settings.auto_push && just_passed,
                });
            }
        }
    }

    // Standalone cards outside any approved workflow commit on their own when done.
    for card in &project.cards {
        let id = &card.meta.id;
        if workflow_tasks.contains(id)
            || workflow_plan::is_planner(card)
            || card.meta.status != Status::Done
        {
            continue;
        }
        let just_passed = passed_set.contains(id.as_str());
        let should_commit = if just_passed {
            true
        } else if request.catch_up {
            let paths = git::task_paths(&project, id)?;
            has_uncommitted_work(root, &paths)?
        } else {
            false
        };
        if should_commit {
            milestones.push(Milestone {
                title: format!("Finish task: {}", card.meta.title),
                tasks: vec![id.clone()],
                push: settings.auto_push && just_passed,
            });
        }
    }

    Ok(CommitPlan { milestones })
}

/// Commit each planned milestone's files, then push if requested.
/// Each step is recorded in the decision log; what failed is returned, and a failed
/// commit does not stop the others.
pub fn carry_out(root: &Path, plan: &CommitPlan) -> Vec<Failure> {
    let project = match Project::load(root) {
        Ok(project) => project,
        Err(err) => return vec![failure("finished steps", &err)],
    };
    let is_done = |task_id: &str| {
        project
            .card(task_id)
            .is_some_and(|card| card.meta.status == Status::Done)
    };
    let mut failures = Vec::new();
    let mut push_labels = Vec::new();
    for milestone in &plan.milestones {
        // Re-check with the git slot held: a substep reopened while waiting must not be committed.
        if !milestone.tasks.iter().all(|id| is_done(id)) {
            continue;
        }
        match commit_milestone(root, &project, milestone) {
            Ok(committed) => {
                if committed && milestone.push {
                    push_labels.push(milestone.title.clone());
                }
            }
            Err(err) => failures.push(failure(&milestone.title, &err)),
        }
    }
    if let Some(err) = push(root, &push_labels) {
        failures.push(err);
    }
    failures
}

fn failure(what: &str, err: &rlab_core::Error) -> Failure {
    Failure {
        what: what.to_string(),
        error: err.to_string(),
    }
}

fn push(root: &Path, push_labels: &[String]) -> Option<Failure> {
    if push_labels.is_empty() {
        return None;
    }
    let pushed = git::push(root).and_then(|_| {
        push_labels
            .iter()
            .try_for_each(|label| decisions::event(root, None, &format!("Pushed commit: {label}")))
    });
    let err = pushed.err()?;
    Some(failure(&push_labels.join(", "), &err))
}

/// Commit every completed major step (or standalone done task) whose outputs have
/// uncommitted git changes. Returns the milestone titles committed.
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
        None => Ok(plan.milestones.into_iter().map(|m| m.title).collect()),
    }
}

fn commit_milestone(
    root: &Path,
    project: &Project,
    milestone: &Milestone,
) -> rlab_core::Result<bool> {
    let message = if milestone.tasks.len() == 1 {
        format!(
            "{}\n\nTask {} passed its independent check.",
            milestone.title, milestone.tasks[0]
        )
    } else {
        format!(
            "{}\n\nSubsteps passed their independent checks: {}.",
            milestone.title,
            milestone.tasks.join(", ")
        )
    };
    let commit = git::commit_tasks(project, &milestone.tasks, &message)?;
    let committed = commit.hash.is_some();
    let task_ref = (milestone.tasks.len() == 1).then_some(milestone.tasks[0].as_str());
    record(root, task_ref, &commit, &milestone.title)?;
    Ok(committed)
}

/// Note the commit, and the files it left out, in the decision log.
fn record(
    root: &Path,
    task: Option<&str>,
    commit: &git::TaskCommit,
    title: &str,
) -> rlab_core::Result<()> {
    if let Some(hash) = &commit.hash {
        decisions::event(root, task, &format!("Committed {title} as {hash}"))?;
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
    decisions::event(root, task, &what)
}

#[cfg(test)]
#[path = "autocommit_tests.rs"]
mod tests;
