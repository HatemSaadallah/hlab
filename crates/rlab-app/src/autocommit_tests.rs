//! Automatic commits against real temp repositories.

use std::process::Command;

use rlab_core::project::trace::{self, TraceEvent, TraceKind};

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

/// A project in git with Assay's settings, `auto_commit` as asked.
fn repo(auto_commit: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "test@example.org"]);
    git(root, &["config", "user.name", "Test"]);
    rlab_core::project::scaffold::init(root, None).unwrap();
    let config = rlab_core::project::layout::config_path(root);
    let existing = std::fs::read_to_string(&config).unwrap_or_default();
    std::fs::write(
        &config,
        format!("{existing}\n[git]\nauto_commit = {auto_commit}\n"),
    )
    .unwrap();
    dir
}

/// A project in git with one card at `status` whose notes were recorded as produced.
fn project(status: &str, auto_commit: bool) -> (tempfile::TempDir, String) {
    let dir = repo(auto_commit);
    let root = dir.path();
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
    (dir, id)
}

fn passed(task: &str) -> Request {
    Request {
        passed: vec![task.to_string()],
        ..Request::default()
    }
}

#[test]
fn a_done_substep_that_was_never_committed_is_caught_up() {
    let (dir, id) = project("done", true);
    let committed = catch_up(dir.path()).unwrap();
    assert_eq!(committed, [id]);
    let files = git(dir.path(), &["log", "--name-only", "--format="]);
    assert!(files.lines().any(|file| file == "notes.md"), "{files}");
    assert!(catch_up(dir.path()).unwrap().is_empty());
}

#[test]
fn a_substep_reopened_while_its_commit_waited_is_not_committed() {
    let (dir, id) = project("done", true);
    let root = dir.path();
    let plan = plan(root, &passed(&id)).unwrap();
    // Reopened (and its notes edited) while the commit waited for the git slot.
    let path = rlab_core::project::layout::cards_dir(root).join(format!("{id}.md"));
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("status: done", "status: implement")).unwrap();
    assert!(carry_out(root, &plan).is_empty());
    let tracked = git(root, &["ls-files"]);
    assert!(!tracked.lines().any(|file| file == "notes.md"), "{tracked}");
}

#[test]
fn unfinished_substeps_and_projects_without_auto_commit_are_left_alone() {
    let (dir, _) = project("implement", true);
    assert!(catch_up(dir.path()).unwrap().is_empty());
    let (dir, _) = project("done", false);
    assert!(catch_up(dir.path()).unwrap().is_empty());
}

#[test]
fn a_substep_taken_out_of_the_workflow_is_committed_on_its_own_as_dropped() {
    let (dir, id) = project("abandoned", true);
    let root = dir.path();
    assert_eq!(catch_up(root).unwrap(), std::slice::from_ref(&id));
    let message = git(root, &["log", "-1", "--format=%B"]);
    assert_eq!(
        message.trim(),
        format!("Drop substep: Write notes\n\nTask {id} was taken out of the workflow.")
    );
    let files = git(root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(files.contains(&format!(".rlab/cards/{id}.md")), "{files}");
    assert!(!files.lines().any(|file| file == "notes.md"), "{files}");
    assert!(catch_up(root).unwrap().is_empty());
}

#[test]
fn a_dropped_substep_whose_trace_changed_again_is_committed_again() {
    let (dir, id) = project("abandoned", true);
    let root = dir.path();
    catch_up(root).unwrap();
    let stopped = TraceEvent::now(&id, "work", TraceKind::StepDone);
    let path = rlab_core::project::layout::traces_dir(root).join(format!("{id}.jsonl"));
    trace::append(&path, &stopped).unwrap();
    assert_eq!(catch_up(root).unwrap(), [id]);
}

#[test]
fn a_discarded_planner_is_not_committed_as_a_dropped_substep() {
    let dir = repo(true);
    let root = dir.path();
    let planner = rlab_core::project::plan::start_planning(root, "Compare rates").unwrap();
    rlab_core::project::plan::discard_planner(root, &planner.meta.id).unwrap();
    assert!(catch_up(root).unwrap().is_empty());
}

#[test]
fn records_are_committed_in_the_name_of_the_revision_just_approved() {
    let dir = repo(true);
    let root = dir.path();
    let request = Request {
        approved_revision: Some(2),
        ..Request::default()
    };
    let plan = plan(root, &request).unwrap();
    assert!(carry_out(root, &plan).is_empty());
    let subject = git(root, &["log", "-1", "--format=%s"]);
    assert_eq!(subject.trim(), "Approve workflow revision 2");
}

#[test]
fn an_approved_revision_is_not_committed_without_auto_commit() {
    let dir = repo(false);
    let request = Request {
        approved_revision: Some(2),
        ..Request::default()
    };
    assert!(plan(dir.path(), &request).unwrap().is_empty());
}
