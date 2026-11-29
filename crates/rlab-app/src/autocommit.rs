//! Committing a substep's work on its own once it passes its independent check, and
//! pushing it, as `[git]` in rlab's project settings asks. A catch-up pass commits any
//! done substep whose commit was missed (the check finished while rlab was closed, or the
//! commit failed), so nothing depends on rlab seeing the moment a check passes.

use std::path::Path;

use rlab_core::git;
use rlab_core::project::{Project, decisions, settings};
use rlab_core::types::Status;

/// What an automatic-commit pass will do, worked out without changing the repository.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommitPlan {
    /// Substeps to commit, each on its own.
    pub tasks: Vec<String>,
    /// Substeps that just passed their check, whose commits `auto_push` sends.
    pub push_for: Vec<String>,
}

impl CommitPlan {
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }
}

/// A commit or push that failed: what it was for, and why.
#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub what: String,
    pub error: String,
}

/// With `auto_commit`, the substeps in `passed` (they just passed their check) and, on a
/// catch-up pass, every done substep whose card git has not seen in its final state.
pub fn plan(root: &Path, passed: &[String], catch_up: bool) -> rlab_core::Result<CommitPlan> {
    let settings = settings::load_git(root)?;
    if !settings.auto_commit || !git::is_repo(root) {
        return Ok(CommitPlan::default());
    }
    let mut tasks = passed.to_vec();
    if catch_up {
        let project = Project::load(root)?;
        for task in git::uncommitted_cards(root)? {
            let done = project
                .card(&task)
                .is_some_and(|card| card.meta.status == Status::Done);
            if done && !tasks.contains(&task) {
                tasks.push(task);
            }
        }
    }
    let push_for = if settings.auto_push {
        passed.to_vec()
    } else {
        Vec::new()
    };
    Ok(CommitPlan { tasks, push_for })
}

/// Commit each planned substep's own files (after rlab's own records, if those changed),
/// then push when asked. Each step is recorded in the decision log; what failed is
/// returned, and a failed substep does not stop the others.
pub fn carry_out(root: &Path, plan: &CommitPlan) -> Vec<Failure> {
    // Read the cards again now, with the git slot held: a substep reopened since the plan
    // was made is no longer done, and committing it would present unchecked work as
    // having passed its independent check.
    let project = match Project::load(root) {
        Ok(project) => project,
        Err(err) => {
            return vec![Failure {
                what: "finished substeps".to_string(),
                error: err.to_string(),
            }];
        }
    };
    let still_done = |task: &String| {
        project
            .card(task)
            .is_some_and(|card| card.meta.status == Status::Done)
    };
    let mut failures = Vec::new();
    for task in plan.tasks.iter().filter(|task| still_done(task)) {
        if let Err(err) = commit_done(root, task) {
            failures.push(Failure {
                what: task.clone(),
                error: err.to_string(),
            });
        }
    }
    let push_for: Vec<&String> = plan
        .push_for
        .iter()
        .filter(|task| still_done(task))
        .collect();
    if push_for.is_empty() {
        return failures;
    }
    let pushed = git::push(root).and_then(|_| {
        push_for
            .iter()
            .try_for_each(|task| decisions::event(root, Some(task), "Pushed the substep's commit"))
    });
    if let Err(err) = pushed {
        let names: Vec<&str> = push_for.iter().map(|task| task.as_str()).collect();
        failures.push(Failure {
            what: names.join(", "),
            error: err.to_string(),
        });
    }
    failures
}

/// Commit every done substep whose card git has not seen in its final state, here and
/// now. Returns the substeps committed.
pub fn catch_up(root: &Path) -> rlab_core::Result<Vec<String>> {
    let plan = plan(root, &[], true)?;
    match carry_out(root, &plan).into_iter().next() {
        Some(failure) => Err(rlab_core::Error::Config(failure.error)),
        None => Ok(plan.tasks),
    }
}

fn commit_done(root: &Path, task: &str) -> rlab_core::Result<()> {
    if let Some(hash) = git::commit_records(root)? {
        decisions::event(
            root,
            None,
            &format!("Committed rlab's workflow and settings as {hash}"),
        )?;
    }
    let project = Project::load(root)?;
    let title = project
        .card(task)
        .map_or(task, |card| card.meta.title.as_str());
    let message = format!("Finish substep: {title}\n\nTask {task} passed its independent check.");
    let commit = git::commit_task(&project, task, &message)?;
    if let Some(hash) = &commit.hash {
        decisions::event(
            root,
            Some(task),
            &format!("Committed the substep's work as {hash}"),
        )?;
    }
    if !commit.left_out.is_empty() {
        let limit_mb = git::LARGE_FILE_BYTES / (1024 * 1024);
        let weights = git::WEIGHT_EXTENSIONS.map(|extension| format!(".{extension}"));
        decisions::event(
            root,
            Some(task),
            &format!(
                "Left {} file(s) out of the commit, model weights ({}) or files over {limit_mb} MB (add them to .gitignore or commit them yourself): {}",
                commit.left_out.len(),
                weights.join(", "),
                commit.left_out.join(", ")
            ),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn git(root: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// A project in git with one card at `status` whose notes were recorded as produced.
    fn project(status: &str, auto_commit: bool) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "test@example.org"]);
        git(root, &["config", "user.name", "Test"]);
        rlab_core::project::scaffold::init(root, None).unwrap();
        let kind = rlab_core::types::Kind::Feature;
        let card = rlab_core::project::scaffold::new_card(root, kind, "Write notes", None).unwrap();
        let id = card.meta.id.clone();
        let path = rlab_core::project::layout::cards_dir(root).join(format!("{id}.md"));
        let text = std::fs::read_to_string(&path).unwrap();
        let text = text.replace(
            &format!("status: {}", card.meta.status.name()),
            &format!("status: {status}"),
        );
        std::fs::write(&path, text).unwrap();
        std::fs::write(root.join("notes.md"), "notes").unwrap();
        let files = ["notes.md".to_string()];
        rlab_core::workflow::record_changed_files(root, &id, "work", &files).unwrap();
        let config = rlab_core::project::layout::config_path(root);
        let existing = std::fs::read_to_string(&config).unwrap_or_default();
        std::fs::write(
            &config,
            format!("{existing}\n[git]\nauto_commit = {auto_commit}\n"),
        )
        .unwrap();
        (dir, id)
    }

    #[test]
    fn a_done_substep_that_was_never_committed_is_caught_up() {
        let (dir, id) = project("done", true);
        let committed = catch_up(dir.path()).unwrap();
        assert_eq!(committed, [id]);
        let files = git(dir.path(), &["log", "--name-only", "--format="]);
        assert!(files.contains("notes.md"), "{files}");
        assert!(catch_up(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn a_substep_reopened_while_its_commit_waited_is_not_committed() {
        let (dir, id) = project("done", true);
        let root = dir.path();
        let plan = plan(root, std::slice::from_ref(&id), false).unwrap();
        // Reopened (and its notes edited) while the commit waited for the git slot.
        let path = rlab_core::project::layout::cards_dir(root).join(format!("{id}.md"));
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("status: done", "status: implement")).unwrap();
        assert!(carry_out(root, &plan).is_empty());
        let tracked = git(root, &["ls-files"]);
        assert!(!tracked.contains("notes.md"), "{tracked}");
    }

    #[test]
    fn unfinished_substeps_and_projects_without_auto_commit_are_left_alone() {
        let (dir, _) = project("implement", true);
        assert!(catch_up(dir.path()).unwrap().is_empty());
        let (dir, _) = project("done", false);
        assert!(catch_up(dir.path()).unwrap().is_empty());
    }
}
