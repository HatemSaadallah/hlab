//! What a revision does downstream and at its edges: removed and replaced substeps,
//! chains of out-of-date work, dependency-only changes, rule files behind links, and the
//! decision log as part of the approval.

use super::tests::{approved, drafted, notebook_change, set_status, verdict, workflow};
use super::*;
use crate::project::Project;
use crate::project::decisions::Author;
use crate::project::plan::proposal::tests::substep;
use crate::project::plan::store;
use crate::types::{ChangeKind, Status, Verdict};

/// Replace `data` with `fresh-data`; keep the rest pointing at the replacement.
fn replace_data() -> RevisionProposal {
    let mut revised = workflow();
    let steps = &mut revised.major_steps[0].substeps;
    steps[0] = substep("fresh-data", &[]);
    steps[1].depends_on = vec!["fresh-data".to_string()];
    let mut replace = verdict("data", Verdict::Replace, "a cleaner split");
    replace.replaced_by = vec!["fresh-data".to_string()];
    RevisionProposal {
        summary: "Prepare the data again from scratch.".to_string(),
        workflow: revised,
        verdicts: vec![
            replace,
            verdict("train", Verdict::Keep, ""),
            verdict("eval", Verdict::Keep, ""),
            verdict("notes", Verdict::Keep, ""),
        ],
        rules: Vec::new(),
    }
}

#[test]
fn replacing_a_prerequisite_makes_the_whole_started_chain_out_of_date() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    for id in ["data", "train", "eval"] {
        set_status(dir.path(), &manifest, id, Status::Done);
    }
    let project = Project::load(dir.path()).unwrap();
    let diff = diff(&manifest, &project, &replace_data());
    let change = |id: &str| diff.entry(id).unwrap().change;
    assert_eq!(change("data"), ChangeKind::Replaced);
    assert_eq!(change("fresh-data"), ChangeKind::New);
    assert_eq!(change("train"), ChangeKind::OutOfDate);
    assert_eq!(
        change("eval"),
        ChangeKind::OutOfDate,
        "out of date because train is"
    );
    assert_eq!(diff.entry("eval").unwrap().because_of, ["train"]);
    assert_eq!(change("notes"), ChangeKind::Unchanged);
}

#[test]
fn a_removed_substep_is_abandoned_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let before = approved(root);
    let mut change = notebook_change();
    change.verdicts[3] = verdict("notes", Verdict::Remove, "the report is enough");
    change.workflow.major_steps.pop();
    let planner = start_revision(root, "Drop the notes", Author::Researcher)
        .unwrap()
        .meta
        .id;
    let draft = propose_revision(root, &planner, &change).unwrap();
    let applied = approve_revision(root, &planner, &draft).unwrap();
    let notes = before.task_of("notes").unwrap();
    let project = Project::load(root).unwrap();
    assert_eq!(project.card(notes).unwrap().meta.status, Status::Abandoned);
    let retired = applied.manifest.retired_task(notes).unwrap();
    assert_eq!(
        (retired.verdict, retired.reason.as_str()),
        (Verdict::Remove, "the report is enough")
    );
    let trace = project.trace(notes).unwrap();
    assert!(
        trace
            .last()
            .unwrap()
            .label()
            .contains("the report is enough")
    );
}

#[test]
fn moving_kept_substeps_alone_is_a_change() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    let mut revised = workflow();
    revised.major_steps[0].substeps[3].depends_on = vec!["eval".to_string()];
    let change = RevisionProposal {
        summary: "Write the notes after the evaluation.".to_string(),
        workflow: revised,
        verdicts: ["data", "train", "eval", "notes"]
            .map(|id| verdict(id, Verdict::Keep, ""))
            .to_vec(),
        rules: Vec::new(),
    };
    assert!(validate(&change, &manifest).is_ok());
}

#[cfg(unix)]
#[test]
fn a_rule_file_behind_a_symbolic_link_is_refused_and_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::os::unix::fs::symlink(outside.path(), root.join("external")).unwrap();
    let (before, planner, _) = drafted(root);
    let mut change = notebook_change();
    change.rules[0].file = "external/AGENTS.md".to_string();
    let draft = propose_revision(root, &planner, &change).unwrap();
    let refused = approve_revision(root, &planner, &draft)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("symbolic link"), "{refused}");
    assert!(!outside.path().join("AGENTS.md").exists());
    assert_eq!(store::load_manifest(root).unwrap().unwrap(), before);
    let log = std::fs::read_to_string(crate::project::decisions::path(root)).unwrap();
    assert!(
        !log.contains("Approved revision 2"),
        "the log is part of the approval"
    );
}

#[test]
fn the_planner_reads_declared_outputs_and_check_results() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let manifest = approved(root);
    let task = manifest.task_of("data").unwrap();
    let mut plan = workflow();
    plan.major_steps[0].substeps[0].produces = vec!["results/{id}.csv".to_string()];
    let mut with_outputs = manifest.clone();
    with_outputs.proposal = plan;
    crate::util::fs::write_json(&crate::project::layout::workflow_path(root), &with_outputs)
        .unwrap();
    let checks = crate::checker::checks_dir(root, task);
    std::fs::create_dir_all(&checks).unwrap();
    let record = serde_json::json!({ "number": 1, "card": task, "passed": true, "results": [], "reviewed": {} });
    std::fs::write(checks.join("001.json"), record.to_string()).unwrap();
    let text = context(root).unwrap();
    assert!(
        text.contains(&format!("outputs: results/{task}.csv")),
        "{text}"
    );
    assert!(text.contains("latest independent check: passed"), "{text}");
}

#[test]
fn a_kept_substep_that_stops_waiting_for_redone_work_is_shown_as_rewired() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    for id in ["data", "train"] {
        set_status(dir.path(), &manifest, id, Status::Done);
    }
    // `data` is redone, and `train` (kept) no longer builds on it, which also keeps it
    // from going out of date: the review has to show that.
    let mut revised = workflow();
    revised.major_steps[0].substeps[1].depends_on = Vec::new();
    let change = RevisionProposal {
        summary: "Redo the data as a notebook.".to_string(),
        workflow: revised,
        verdicts: vec![
            verdict("data", Verdict::Redo, "as a notebook"),
            verdict("train", Verdict::Keep, ""),
            verdict("eval", Verdict::Keep, ""),
            verdict("notes", Verdict::Keep, ""),
        ],
        rules: Vec::new(),
    };
    let project = Project::load(dir.path()).unwrap();
    let diff = diff(&manifest, &project, &change);
    let train = diff.entry("train").unwrap();
    assert_eq!(train.change, ChangeKind::Unchanged);
    assert_eq!(train.dependencies_dropped, ["data"]);
    assert!(train.dependencies_added.is_empty());
    assert!(diff.entry("eval").unwrap().dependencies_dropped.is_empty());
}
