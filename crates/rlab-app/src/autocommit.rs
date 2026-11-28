//! Committing a substep's work on its own once it passes its independent check, and
//! pushing it, as `[git]` in rlab's project settings asks. A catch-up pass commits any
//! done substep whose commit was missed (the check finished while rlab was closed, or the
//! commit failed), so nothing depends on rlab seeing the moment a check passes.

use std::path::Path;

use rlab_core::git;
use rlab_core::project::{Project, decisions, settings};
use rlab_core::types::Status;

/// With `auto_commit`, commit `task`'s own files (after rlab's own records, if those
/// changed); with `auto_push`, push them too. Each is recorded in the decision log.
pub fn after_check_passed(root: &Path, task: &str) -> rlab_core::Result<()> {
    let settings = settings::load_git(root)?;
    if !settings.auto_commit || !git::is_repo(root) {
        return Ok(());
    }
    commit_done(root, task)?;
    if settings.auto_push {
        git::push(root)?;
        decisions::event(root, Some(task), "Pushed the substep's commit")?;
    }
    Ok(())
}

/// Commit every done substep whose card git has not seen in its final state. Returns
/// the substeps committed.
pub fn catch_up(root: &Path) -> rlab_core::Result<Vec<String>> {
    let settings = settings::load_git(root)?;
    if !settings.auto_commit || !git::is_repo(root) {
        return Ok(Vec::new());
    }
    let project = Project::load(root)?;
    let mut committed = Vec::new();
    for task in git::uncommitted_cards(root)? {
        let done = project
            .card(&task)
            .is_some_and(|card| card.meta.status == Status::Done);
        if done {
            commit_done(root, &task)?;
            committed.push(task);
        }
    }
    Ok(committed)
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
    if !commit.too_large.is_empty() {
        let limit_mb = git::LARGE_FILE_BYTES / (1024 * 1024);
        decisions::event(
            root,
            Some(task),
            &format!(
                "Left {} file(s) over {limit_mb} MB out of the commit (add them to .gitignore or commit them yourself): {}",
                commit.too_large.len(),
                commit.too_large.join(", ")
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
    fn unfinished_substeps_and_projects_without_auto_commit_are_left_alone() {
        let (dir, _) = project("implement", true);
        assert!(catch_up(dir.path()).unwrap().is_empty());
        let (dir, _) = project("done", false);
        assert!(catch_up(dir.path()).unwrap().is_empty());
    }
}
