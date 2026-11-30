//! Assay's workflow-level records: what goes into their commit, against real temp repos.

use super::*;
use crate::project::decisions::Author;
use crate::project::plan::proposal::tests::{proposal, substep};
use crate::project::plan::revision::{self, RevisionProposal, RuleChange, SubstepVerdict};
use crate::project::plan::{self, Proposal, WorkflowManifest, store};
use crate::project::trace::{self, Role, TraceEvent, TraceKind};
use crate::types::Verdict;

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]).unwrap();
    git(root, &["config", "user.email", "test@example.org"]).unwrap();
    git(root, &["config", "user.name", "Test"]).unwrap();
    crate::project::scaffold::init(root, None).unwrap();
    // These legacy record-commit tests exercise committing `.rlab/` directly.
    std::fs::write(root.join(".gitignore"), ".rlab/state/\n").unwrap();
    dir
}

fn workflow() -> Proposal {
    proposal(vec![substep("data", &[]), substep("train", &["data"])])
}

fn approved(root: &Path) -> WorkflowManifest {
    let planner = plan::start_planning(root, "Prepare data, then train").unwrap();
    let draft = store::save_draft(root, &planner.meta.id, &workflow()).unwrap();
    plan::approve(root, &planner.meta.id, &draft).unwrap()
}

/// The agent of `substep` has said something: it started, though its card stays `plan`.
fn start_agent(root: &Path, manifest: &WorkflowManifest, substep: &str) {
    let task = manifest.task_of(substep).unwrap();
    let said = TraceKind::Message {
        session: "s".to_string(),
        uuid: "u".to_string(),
        role: Role::Agent,
        summary: "Reading the data".to_string(),
        text: None,
    };
    let path = layout::traces_dir(root).join(format!("{task}.jsonl"));
    trace::append(&path, &TraceEvent::now(task, "work", said)).unwrap();
}

fn card(manifest: &WorkflowManifest, substep: &str) -> String {
    format!(".rlab/cards/{}.md", manifest.task_of(substep).unwrap())
}

fn committed_files(root: &Path) -> String {
    git(root, &["show", "--name-status", "--format=", "HEAD"]).unwrap()
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn the_workflow_and_lead_traces_and_the_decision_log_are_committed_with_records() {
    let dir = repo();
    let root = dir.path();
    write(root, ".rlab/traces/workflow-p0001.jsonl", "{}\n");
    write(root, ".rlab/traces/lead.jsonl", "{}\n");
    crate::project::decisions::event(root, None, "Something happened").unwrap();
    assert!(commit_records(root).unwrap().is_some());
    let committed = committed_files(root);
    assert!(
        committed.contains(".rlab/traces/workflow-p0001.jsonl"),
        "{committed}"
    );
    assert!(committed.contains(".rlab/traces/lead.jsonl"), "{committed}");
    assert!(
        committed.contains("research/decision-log.md"),
        "{committed}"
    );
}

#[test]
fn a_substeps_trace_is_not_committed_with_records() {
    let dir = repo();
    let root = dir.path();
    write(root, ".rlab/traces/e0007-train.jsonl", "{}\n");
    commit_records(root).unwrap();
    let tracked = git(root, &["ls-files"]).unwrap();
    assert!(!tracked.contains("e0007-train"), "{tracked}");
}

#[test]
fn cards_of_substeps_that_have_not_started_are_committed_with_records() {
    let dir = repo();
    let root = dir.path();
    let manifest = approved(root);
    commit_records(root).unwrap();
    let committed = committed_files(root);
    assert!(committed.contains(&card(&manifest, "data")), "{committed}");
    let train_trace = format!(".rlab/traces/{}.jsonl", manifest.task_of("train").unwrap());
    assert!(committed.contains(&train_trace), "{committed}");
}

#[test]
fn a_substep_whose_agent_started_keeps_its_card_out_of_records() {
    let dir = repo();
    let root = dir.path();
    let manifest = approved(root);
    start_agent(root, &manifest, "data");
    commit_records(root).unwrap();
    let committed = committed_files(root);
    assert!(!committed.contains(&card(&manifest, "data")), "{committed}");
    assert!(committed.contains(&card(&manifest, "train")), "{committed}");
}

#[test]
fn a_planner_card_approval_removed_is_committed_as_removed() {
    let dir = repo();
    let root = dir.path();
    let planner = plan::start_planning(root, "Prepare data, then train").unwrap();
    let draft = store::save_draft(root, &planner.meta.id, &workflow()).unwrap();
    super::super::commit_everything(root, "Planning").unwrap();
    plan::approve(root, &planner.meta.id, &draft).unwrap();
    commit_records(root).unwrap();
    let committed = committed_files(root);
    let removed = format!("D\t.rlab/cards/{}.md", planner.meta.id);
    assert!(committed.contains(&removed), "{committed}");
}

/// Keep data and train, add a report, and add a rule to AGENTS.md.
fn report_change() -> RevisionProposal {
    let mut revised = workflow();
    revised.major_steps[0]
        .substeps
        .push(substep("report", &["train"]));
    let keep = |id: &str| SubstepVerdict {
        substep: id.to_string(),
        verdict: Verdict::Keep,
        reason: String::new(),
        replaced_by: Vec::new(),
    };
    RevisionProposal {
        summary: "Write a report.".to_string(),
        workflow: revised,
        verdicts: vec![keep("data"), keep("train")],
        rules: vec![RuleChange {
            file: "AGENTS.md".to_string(),
            change: "Reports cite runs".to_string(),
            text: "- Every number in a report names its run.".to_string(),
        }],
    }
}

/// The workflow with `report_change` approved as revision 2, everything else committed.
fn revised(root: &Path) -> WorkflowManifest {
    approved(root);
    super::super::commit_everything(root, "Revision 1").unwrap();
    let planner = revision::start_revision(root, "Add a report", Author::Researcher)
        .unwrap()
        .meta
        .id;
    let draft = revision::propose_revision(root, &planner, &report_change()).unwrap();
    revision::approve_revision(root, &planner, &draft)
        .unwrap()
        .manifest
}

#[test]
fn an_approved_revision_is_committed_under_its_own_message() {
    let dir = repo();
    let root = dir.path();
    revised(root);
    assert!(commit_approved_revision(root, 2).unwrap().is_some());
    let subject = git(root, &["log", "-1", "--format=%s"]).unwrap();
    assert_eq!(subject.trim(), "Approve workflow revision 2");
    let committed = committed_files(root);
    assert!(committed.contains(".rlab/workflow.json"), "{committed}");
    assert!(committed.contains(".rlab/workflow-history/"), "{committed}");
}

#[test]
fn rule_files_an_approved_revision_wrote_are_committed_with_its_approval() {
    let dir = repo();
    let root = dir.path();
    revised(root);
    commit_approved_revision(root, 2).unwrap();
    let committed = committed_files(root);
    assert!(committed.contains("AGENTS.md"), "{committed}");
}

#[test]
fn a_rule_file_edited_after_its_revision_was_committed_stays_out_of_records() {
    let dir = repo();
    let root = dir.path();
    revised(root);
    commit_approved_revision(root, 2).unwrap();
    // An agent at work may edit a rule file next to its code.
    write(root, "AGENTS.md", "- An agent's edit in progress.\n");
    write(root, ".rlab/traces/lead.jsonl", "{}\n");
    assert!(commit_records(root).unwrap().is_some());
    let committed = committed_files(root);
    assert!(!committed.contains("AGENTS.md"), "{committed}");
}

#[test]
fn a_substep_a_revision_added_is_committed_with_it_before_it_starts() {
    let dir = repo();
    let root = dir.path();
    let manifest = revised(root);
    commit_approved_revision(root, 2).unwrap();
    let committed = committed_files(root);
    assert!(
        committed.contains(&card(&manifest, "report")),
        "{committed}"
    );
}
