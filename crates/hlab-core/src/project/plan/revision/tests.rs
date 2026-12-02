//! Revisions against real temp projects: a workflow is planned and approved, some of its
//! substeps are finished, and a change to it is drafted, checked and approved.

use std::path::Path;

use super::*;
use crate::project::Project;
use crate::project::decisions::Author;
use crate::project::plan::proposal::tests::{proposal, substep};
use crate::project::plan::proposal::{MajorStep, Proposal};
use crate::project::plan::{self, WorkflowManifest, store};
use crate::project::trace::{self, Role, TraceEvent, TraceKind};
use crate::types::{ChangeKind, Gate, GateState, Status, Verdict};

/// data → train → eval, and notes on its own.
pub(super) fn workflow() -> Proposal {
    proposal(vec![
        substep("data", &[]),
        substep("train", &["data"]),
        substep("eval", &["train"]),
        substep("notes", &[]),
    ])
}

pub(super) fn approved(root: &Path) -> WorkflowManifest {
    let planner = plan::start_planning(root, "Prepare data, train, evaluate").unwrap();
    let revision = store::save_draft(root, &planner.meta.id, &workflow()).unwrap();
    plan::approve(root, &planner.meta.id, &revision).unwrap()
}

/// Mark a substep's card with `status`, with agent activity in its trace.
pub(super) fn set_status(root: &Path, manifest: &WorkflowManifest, substep: &str, status: Status) {
    let project = Project::load(root).unwrap();
    let task = manifest.task_of(substep).unwrap();
    let mut card = project.card(task).unwrap().clone();
    card.meta.status = status;
    if status == Status::Done {
        card.meta.gates.insert(Gate::G4, GateState::Pass);
        card.meta.step = "check".to_string();
    }
    let path = crate::project::layout::cards_dir(root).join(format!("{task}.md"));
    std::fs::write(path, card.render().unwrap()).unwrap();
    let message = TraceKind::Message {
        session: "s".to_string(),
        uuid: "u".to_string(),
        role: Role::Agent,
        summary: "Working on it".to_string(),
        text: None,
    };
    trace::append(
        &project.trace_path(task),
        &TraceEvent::now(task, "work", message),
    )
    .unwrap();
}

pub(super) fn verdict(substep: &str, verdict: Verdict, reason: &str) -> SubstepVerdict {
    SubstepVerdict {
        substep: substep.to_string(),
        verdict,
        reason: reason.to_string(),
        replaced_by: Vec::new(),
    }
}

/// Redo `data` as notebooks, replace `notes` with `report`, keep the rest.
pub(super) fn notebook_change() -> RevisionProposal {
    let mut revised = workflow();
    revised.major_steps[0].substeps[0].summary = "Rewrite as a notebook".to_string();
    revised.major_steps[0]
        .substeps
        .retain(|step| step.id != "notes");
    revised.major_steps.push(MajorStep {
        id: "write".to_string(),
        title: "Write".to_string(),
        summary: String::new(),
        substeps: vec![substep("report", &["eval"])],
    });
    let mut replace = verdict("notes", Verdict::Replace, "a report replaces loose notes");
    replace.replaced_by = vec!["report".to_string()];
    RevisionProposal {
        summary: "Rewrite the finished code as Jupyter notebooks.".to_string(),
        workflow: revised,
        verdicts: vec![
            verdict(
                "data",
                Verdict::Redo,
                "Rewrite the pipeline as notebooks/data.ipynb",
            ),
            verdict("train", Verdict::Keep, ""),
            verdict("eval", Verdict::Keep, ""),
            replace,
        ],
        rules: vec![RuleChange {
            file: "AGENTS.md".to_string(),
            change: "Code lives in notebooks".to_string(),
            text: "- Write analysis code as Jupyter notebooks under `notebooks/`.".to_string(),
        }],
    }
}

/// A workflow with data and train done, and a drafted notebook change. Returns the
/// manifest, the revision planner and the draft's revision.
pub(super) fn drafted(root: &Path) -> (WorkflowManifest, String, String) {
    let manifest = approved(root);
    set_status(root, &manifest, "data", Status::Done);
    set_status(root, &manifest, "train", Status::Done);
    let planner = start_revision(
        root,
        "Rewrite finished code as notebooks",
        Author::Researcher,
    )
    .unwrap()
    .meta
    .id;
    let revision = propose_revision(root, &planner, &notebook_change()).unwrap();
    (manifest, planner, revision)
}

fn error_of(proposal: &RevisionProposal, manifest: &WorkflowManifest) -> String {
    validate(proposal, manifest).unwrap_err().to_string()
}

#[test]
fn a_revision_needs_an_approved_workflow_and_no_other_planner() {
    let dir = tempfile::tempdir().unwrap();
    crate::project::scaffold::init(dir.path(), None).unwrap();
    let refused = start_revision(dir.path(), "Use notebooks", Author::Researcher).unwrap_err();
    assert!(
        refused.to_string().contains("no approved workflow"),
        "{refused}"
    );
    approved(dir.path());
    let planner = start_revision(dir.path(), "Use notebooks", Author::Lead).unwrap();
    assert!(is_revision_planner(&planner));
    assert_eq!(planner.meta.title, "Change: Use notebooks");
    let second = start_revision(dir.path(), "Also this", Author::Researcher).unwrap_err();
    assert!(
        second.to_string().contains("already being drafted"),
        "{second}"
    );
}

#[test]
fn a_revision_planner_cannot_propose_a_new_workflow() {
    let dir = tempfile::tempdir().unwrap();
    approved(dir.path());
    let planner = start_revision(dir.path(), "Use notebooks", Author::Researcher).unwrap();
    let refused = plan::propose(dir.path(), &planner.meta.id, &workflow()).unwrap_err();
    assert!(refused.to_string().contains("submit_revision"), "{refused}");
}

#[test]
fn every_current_substep_needs_one_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    let mut change = notebook_change();
    change.verdicts.retain(|given| given.substep != "eval");
    assert!(error_of(&change, &manifest).contains("missing: eval"));
}

#[test]
fn a_kept_substep_whose_work_changed_must_be_redone() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    let mut change = notebook_change();
    change.verdicts[0] = verdict("data", Verdict::Keep, "");
    assert!(error_of(&change, &manifest).contains("is kept but its work changed"));
}

#[test]
fn a_replaced_substep_names_new_substeps_that_replace_it() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    let mut change = notebook_change();
    change.verdicts[3].replaced_by = vec!["train".to_string()];
    assert!(error_of(&change, &manifest).contains("which is not a new substep"));
    change.verdicts[3].replaced_by.clear();
    assert!(error_of(&change, &manifest).contains("name the new substeps"));
}

#[test]
fn rule_changes_only_add_to_project_rule_files() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    let mut change = notebook_change();
    for file in [
        "../AGENTS.md",
        ".hlab/AGENTS.md",
        "src/main.py",
        "/etc/AGENTS.md",
    ] {
        change.rules[0].file = file.to_string();
        assert!(
            error_of(&change, &manifest).contains("only a project AGENTS.md"),
            "{file}"
        );
    }
}

#[test]
fn a_revision_that_keeps_everything_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    let change = RevisionProposal {
        summary: "Nothing".to_string(),
        workflow: workflow(),
        verdicts: ["data", "train", "eval", "notes"]
            .map(|id| verdict(id, Verdict::Keep, ""))
            .to_vec(),
        rules: Vec::new(),
    };
    assert!(error_of(&change, &manifest).contains("changes nothing"));
}

#[test]
fn work_built_on_a_redone_substep_is_out_of_date_and_unstarted_work_just_waits() {
    let dir = tempfile::tempdir().unwrap();
    let (manifest, _, _) = drafted(dir.path());
    let project = Project::load(dir.path()).unwrap();
    let diff = diff(&manifest, &project, &notebook_change());
    let change = |id: &str| diff.entry(id).unwrap().change;
    assert_eq!(change("data"), ChangeKind::Redo);
    assert_eq!(change("train"), ChangeKind::OutOfDate);
    assert_eq!(change("eval"), ChangeKind::Unchanged);
    assert_eq!(change("report"), ChangeKind::New);
    assert_eq!(change("notes"), ChangeKind::Replaced);
    let train = diff.entry("train").unwrap();
    assert_eq!(train.because_of, ["data"]);
    assert!(
        train.reason.contains("Built on “Do data”"),
        "{}",
        train.reason
    );
    assert_eq!(diff.entry("report").unwrap().reason, "Replaces “Do notes”");
}

#[test]
fn approving_carries_out_the_diff_and_keeps_the_old_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (before, planner, revision) = drafted(root);
    let applied = approve_revision(root, &planner, &revision).unwrap();
    let after = store::load_manifest(root).unwrap().unwrap();
    assert_eq!(after, applied.manifest);
    assert_eq!(after.revision, 2);
    let history = crate::project::layout::workflow_history_dir(root);
    let archived: WorkflowManifest =
        crate::util::fs::read_json(&history.join(format!("{}-r1.json", before.id)))
            .unwrap()
            .unwrap();
    assert_eq!(archived, before);
    assert!(
        history
            .join(format!("{}-r2-change.json", before.id))
            .exists()
    );

    let project = Project::load(root).unwrap();
    let status = |id: &str| {
        project
            .card(after.task_of(id).unwrap())
            .unwrap()
            .meta
            .status
    };
    let data = project.card(after.task_of("data").unwrap()).unwrap();
    assert_eq!(data.meta.status, Status::Implement);
    assert_eq!(data.meta.step, "work");
    assert_eq!(data.meta.gates[&Gate::G4], GateState::Pending);
    assert_eq!(
        applied.redo_now,
        [(
            data.meta.id.clone(),
            "Rewrite the pipeline as notebooks/data.ipynb".to_string()
        )]
    );
    assert_eq!(status("train"), Status::Stale);
    assert_eq!(status("eval"), Status::Plan);
    assert_eq!(status("report"), Status::Plan);
    let notes_task = before.task_of("notes").unwrap();
    assert_eq!(
        project.card(notes_task).unwrap().meta.status,
        Status::Abandoned
    );
    assert_eq!(applied.retired, [notes_task.to_string()]);
    assert_eq!(after.retired[0].replaced_by, ["report"]);
    assert_eq!(after.results_count_from(notes_task), 2);
    assert_eq!(after.changes["train"].change, ChangeKind::OutOfDate);
    assert!(project.card(&planner).is_none());

    let rules = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(rules.ends_with("- Write analysis code as Jupyter notebooks under `notebooks/`.\n"));
    let log = std::fs::read_to_string(crate::project::decisions::path(root)).unwrap();
    assert!(log.contains("Approved revision 2 of the workflow"), "{log}");
    assert!(
        log.contains("Revision 2: redo: Do data: Rewrite the pipeline"),
        "{log}"
    );
}

#[test]
fn a_change_revised_after_review_is_not_approved() {
    let dir = tempfile::tempdir().unwrap();
    let (_, planner, reviewed) = drafted(dir.path());
    let mut newer = notebook_change();
    newer.summary = "Notebooks, and keep the scripts too.".to_string();
    propose_revision(dir.path(), &planner, &newer).unwrap();
    let refused = approve_revision(dir.path(), &planner, &reviewed).unwrap_err();
    assert!(
        refused.to_string().contains("revised after you reviewed"),
        "{refused}"
    );
    assert_eq!(
        store::load_manifest(dir.path()).unwrap().unwrap().revision,
        1
    );
}

#[test]
fn a_failed_approval_leaves_the_workflow_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (before, planner, revision) = drafted(root);
    let history = crate::project::layout::workflow_history_dir(root);
    std::fs::create_dir_all(&history).unwrap();
    std::fs::write(
        history.join(format!("{}-r2-change.json", before.id)),
        "in the way",
    )
    .unwrap();
    assert!(approve_revision(root, &planner, &revision).is_err());
    assert_eq!(store::load_manifest(root).unwrap().unwrap(), before);
    assert!(!history.join(format!("{}-r1.json", before.id)).exists());
    let project = Project::load(root).unwrap();
    assert_eq!(
        project
            .card(before.task_of("train").unwrap())
            .unwrap()
            .meta
            .status,
        Status::Done
    );
    assert!(project.card(&planner).is_some());
    assert!(
        !root.join("AGENTS.md").exists()
            || !std::fs::read_to_string(root.join("AGENTS.md"))
                .unwrap()
                .contains("notebooks")
    );
}

#[test]
fn an_out_of_date_substep_reruns_once_its_upstream_passes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_, planner, revision) = drafted(root);
    let applied = approve_revision(root, &planner, &revision).unwrap();
    let train = applied.manifest.task_of("train").unwrap();
    assert_eq!(
        applied
            .manifest
            .waiting_on(&Project::load(root).unwrap(), "train"),
        ["data"]
    );
    set_status(root, &applied.manifest, "data", Status::Done);
    let step = crate::workflow::rerun_out_of_date(root, train, "data was redone").unwrap();
    assert_eq!(step, "work");
    let project = Project::load(root).unwrap();
    assert_eq!(project.card(train).unwrap().meta.status, Status::Implement);
    let refused = crate::workflow::rerun_out_of_date(root, train, "again").unwrap_err();
    assert!(refused.to_string().contains("not out of date"));
}

#[test]
fn the_planner_reads_every_substep_with_its_state_and_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path());
    set_status(dir.path(), &manifest, "data", Status::Done);
    let text = context(dir.path()).unwrap();
    assert!(text.contains("revision 1. 1 of 4 substeps done"), "{text}");
    assert!(
        text.contains("`data` Do data [work] — done (passed its independent check)"),
        "{text}"
    );
    assert!(
        text.contains("`train` Do train [work] — not started, or in progress"),
        "{text}"
    );
    assert!(text.contains("depends on: data"), "{text}");
}

#[test]
fn a_discarded_revision_leaves_no_draft_and_allows_another() {
    let dir = tempfile::tempdir().unwrap();
    let (_, planner, _) = drafted(dir.path());
    plan::discard_planner(dir.path(), &planner).unwrap();
    assert!(load_draft(dir.path(), &planner).unwrap().is_none());
    assert!(start_revision(dir.path(), "Try again", Author::Researcher).is_ok());
}
