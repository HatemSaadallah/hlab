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
fn a_done_standalone_task_that_was_never_committed_is_caught_up() {
    let (dir, _id) = project("done", true);
    let committed = catch_up(dir.path()).unwrap();
    assert_eq!(committed, ["Finish task: Write notes"]);
    let files = git(dir.path(), &["log", "--name-only", "--format="]);
    assert!(files.lines().any(|file| file == "notes.md"), "{files}");
    assert!(!files.contains(".rlab/"), "{files}");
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
fn dropped_substeps_and_approved_revisions_do_not_pile_up_commits() {
    let (dir, id) = project("abandoned", true);
    let root = dir.path();
    assert!(catch_up(root).unwrap().is_empty());
    let stopped = TraceEvent::now(&id, "work", TraceKind::StepDone);
    let path = rlab_core::project::layout::traces_dir(root).join(format!("{id}.jsonl"));
    trace::append(&path, &stopped).unwrap();
    assert!(catch_up(root).unwrap().is_empty());
    let request = Request {
        approved_revision: Some(2),
        ..Request::default()
    };
    assert!(plan(root, &request).unwrap().is_empty());
}

#[test]
fn a_workflow_major_step_commits_once_only_when_every_substep_is_done() {
    use rlab_core::project::plan::{self, MajorStep, Proposal, Substep, store};
    let dir = repo(true);
    let root = dir.path();
    let planner = plan::start_planning(root, "Two-substep major step").unwrap();
    let proposal = Proposal {
        title: "Demo workflow".into(),
        kind: rlab_core::types::Kind::Feature,
        summary: "Test milestone commits".into(),
        major_steps: vec![MajorStep {
            id: "core".into(),
            title: "Build core".into(),
            summary: String::new(),
            substeps: vec![
                Substep {
                    id: "part-a".into(),
                    title: "Part A".into(),
                    kind: rlab_core::types::StepKind::Work,
                    summary: "Write part A".into(),
                    depends_on: vec![],
                    produces: vec!["src/part_a.py".into()],
                    tools: vec![],
                    ask: vec![],
                    gate: None,
                    subagent: None,
                    estimate_minutes: None,
                },
                Substep {
                    id: "part-b".into(),
                    title: "Part B".into(),
                    kind: rlab_core::types::StepKind::Work,
                    summary: "Write part B".into(),
                    depends_on: vec![],
                    produces: vec!["src/part_b.py".into()],
                    tools: vec![],
                    ask: vec![],
                    gate: None,
                    subagent: None,
                    estimate_minutes: None,
                },
            ],
        }],
    };
    let draft = store::save_draft(root, &planner.meta.id, &proposal).unwrap();
    let manifest = plan::approve(root, &planner.meta.id, &draft).unwrap();
    let task_a = manifest.task_of("part-a").unwrap().to_string();
    let task_b = manifest.task_of("part-b").unwrap().to_string();

    let mark_done = |id: &str| {
        let path = rlab_core::project::layout::cards_dir(root).join(format!("{id}.md"));
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("status: plan", "status: done")).unwrap();
    };

    // Only Part A finishes: no milestone commit yet.
    std::fs::write(root.join("src/part_a.py"), "a = 1\n").unwrap();
    rlab_core::workflow::record_changed_files(root, &task_a, "work", &["src/part_a.py".into()])
        .unwrap();
    mark_done(&task_a);
    assert!(plan(root, &passed(&task_a)).unwrap().is_empty());
    assert!(catch_up(root).unwrap().is_empty());

    // Part B finishes too: one milestone commit covers both substeps and excludes .rlab/.
    std::fs::write(root.join("src/part_b.py"), "b = 2\n").unwrap();
    rlab_core::workflow::record_changed_files(root, &task_b, "work", &["src/part_b.py".into()])
        .unwrap();
    mark_done(&task_b);
    let p = plan(root, &passed(&task_b)).unwrap();
    assert_eq!(p.milestones.len(), 1);
    assert!(carry_out(root, &p).is_empty());
    let subject = git(root, &["log", "-1", "--format=%s"]);
    assert_eq!(subject.trim(), "Finish step: Build core");
    let files = git(root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(files.contains("src/part_a.py"), "{files}");
    assert!(files.contains("src/part_b.py"), "{files}");
    assert!(!files.contains(".rlab/"), "{files}");
    assert!(catch_up(root).unwrap().is_empty());
}
