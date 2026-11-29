//! Changing an approved workflow, on the workspace's side: holds while the change is
//! drafted, agents after it is approved, and reruns of out-of-date substeps. Agents are a
//! stand-in script that takes messages and never answers.

#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use rlab_app::agents::live::ChatItem;
use rlab_app::workspace::Workspace;
use rlab_core::project::Project;
use rlab_core::project::decisions::Author;
use rlab_core::project::plan::revision::{self, RevisionProposal, SubstepVerdict};
use rlab_core::project::plan::{self, Proposal, WorkflowManifest};
use rlab_core::types::{Status, Verdict};

fn workflow() -> Proposal {
    serde_json::from_value(serde_json::json!({
        "title": "Train", "kind": "experiment",
        "phases": [{ "id": "main", "title": "Main", "substeps": [
            { "id": "data", "title": "Prepare data", "kind": "work", "depends_on": [] },
            { "id": "train", "title": "Train", "kind": "work", "depends_on": ["data"] },
            { "id": "notes", "title": "Notes", "kind": "work", "depends_on": [] }
        ]}]
    }))
    .unwrap()
}

/// A project with the workflow approved and data and train done.
fn project() -> (tempfile::TempDir, Workspace, WorkflowManifest) {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    rlab_core::project::scaffold::init(root, None).unwrap();
    // A checker that does nothing, so no real one ever starts, and room for every agent.
    let config = "[agents]\nmax_sessions = 4\n[check]\ncheckers = [\"none\"]\n[checkers.none]\nbackend = \"command\"\ncommand = [\"false\"]\n";
    fs::write(root.join(".rlab/rlab.toml"), config).unwrap();
    let planner = plan::start_planning(root, "Prepare data, then train").unwrap();
    let draft = plan::save_draft(root, &planner.meta.id, &workflow()).unwrap();
    let manifest = plan::approve(root, &planner.meta.id, &draft).unwrap();
    for substep in ["data", "train"] {
        set_status(root, &manifest, substep, Status::Done);
    }
    fs::create_dir_all(root.join("bin")).unwrap();
    let agent = root.join("bin/agent");
    fs::write(&agent, "#!/bin/sh\ncat > /dev/null\n").unwrap();
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
    let mut workspace = Workspace::open(root, Arc::new(|| {}));
    workspace.agents.binaries.claude = agent.clone();
    workspace.agents.binaries.codex = agent.clone();
    workspace.agents.binaries.agy = agent;
    (folder, workspace, manifest)
}

fn set_status(root: &Path, manifest: &WorkflowManifest, substep: &str, status: Status) {
    let project = Project::load(root).unwrap();
    let task = manifest.task_of(substep).unwrap();
    let mut card = project.card(task).unwrap().clone();
    card.meta.status = status;
    let path = rlab_core::project::layout::cards_dir(root).join(format!("{task}.md"));
    fs::write(path, card.render().unwrap()).unwrap();
    let worked = rlab_core::project::trace::TraceKind::StepDone;
    let event = rlab_core::project::trace::TraceEvent::now(task, "work", worked);
    rlab_core::project::trace::append(&project.trace_path(task), &event).unwrap();
}

/// Redo `data`; keep `train` (it goes out of date) and `notes`.
fn redo_data() -> RevisionProposal {
    let mut revised = workflow();
    revised.major_steps[0].substeps[0].summary = "As notebooks/data.ipynb".to_string();
    let verdict = |substep: &str, verdict: Verdict, reason: &str| SubstepVerdict {
        substep: substep.to_string(),
        verdict,
        reason: reason.to_string(),
        replaced_by: Vec::new(),
    };
    RevisionProposal {
        summary: "Move the data code to a notebook.".to_string(),
        workflow: revised,
        verdicts: vec![
            verdict(
                "data",
                Verdict::Redo,
                "Move the pipeline into notebooks/data.ipynb",
            ),
            verdict("train", Verdict::Keep, ""),
            verdict("notes", Verdict::Keep, ""),
        ],
        rules: Vec::new(),
    }
}

fn status_of(workspace: &Workspace, manifest: &WorkflowManifest, substep: &str) -> Status {
    let project = workspace.project.as_ref().unwrap();
    project
        .card(manifest.task_of(substep).unwrap())
        .unwrap()
        .meta
        .status
}

fn was_told(workspace: &Workspace, task: &str, words: &str) -> bool {
    workspace.agents.live.get(task).is_some_and(|live| {
        live.chat.iter().any(|item| match item {
            ChatItem::User(text) | ChatItem::Notice { text, .. } => text.contains(words),
            _ => false,
        })
    })
}

#[test]
fn asking_for_a_change_holds_unstarted_substeps_and_starts_the_planner() {
    let (_folder, mut workspace, manifest) = project();
    assert!(workspace.request_revision("Rewrite the data step as a notebook"));
    let planner = workspace.selection.card.clone().unwrap();
    assert!(workspace.agents.live.contains_key(&planner));
    let notes = manifest.task_of("notes").unwrap();
    assert!(workspace.agents.held.contains(notes));
    workspace.tick();
    assert!(
        !workspace.agents.live.contains_key(notes),
        "a held substep is not started while the change is open"
    );
}

#[test]
fn a_change_the_lead_asked_for_is_picked_up_on_the_tick() {
    let (_folder, mut workspace, manifest) = project();
    let planner = revision::start_revision(&workspace.root, "Use notebooks", Author::Lead)
        .unwrap()
        .meta
        .id;
    workspace.reload();
    workspace.tick();
    assert!(workspace.agents.live.contains_key(&planner));
    assert!(
        workspace
            .agents
            .held
            .contains(manifest.task_of("notes").unwrap())
    );
}

#[test]
fn discarding_the_change_releases_only_its_own_holds() {
    let (_folder, mut workspace, manifest) = project();
    let notes = manifest.task_of("notes").unwrap().to_string();
    assert!(workspace.request_revision("Use notebooks"));
    let planner = workspace.selection.card.clone().unwrap();
    workspace.discard_plan(&planner);
    assert_eq!(workspace.error, None);
    assert!(!workspace.agents.held.contains(&notes));
}

#[test]
fn a_substep_started_and_stopped_by_hand_during_the_review_stays_stopped() {
    use rlab_app::agents::AgentCommand;
    let (_folder, mut workspace, manifest) = project();
    assert!(workspace.request_revision("Use notebooks"));
    let planner = workspace.selection.card.clone().unwrap();
    let notes = manifest.task_of("notes").unwrap();
    workspace.command(notes, AgentCommand::Start);
    assert!(
        !workspace.agents.held.contains(notes),
        "an explicit start releases it"
    );
    workspace.command(notes, AgentCommand::Stop);
    workspace.discard_plan(&planner);
    assert_eq!(workspace.error, None);
    assert!(workspace.agents.held.contains(notes));
}

#[test]
fn approving_redoes_with_the_note_and_the_out_of_date_substep_reruns_after_it_passes() {
    let (_folder, mut workspace, manifest) = project();
    let root = workspace.root.clone();
    assert!(workspace.request_revision("Use notebooks"));
    let planner = workspace.selection.card.clone().unwrap();
    let draft = revision::propose_revision(&root, &planner, &redo_data()).unwrap();
    let applied = revision::approve_revision(&root, &planner, &draft).unwrap();
    workspace.revision_approved(&planner, &applied);

    let data = manifest.task_of("data").unwrap();
    let train = manifest.task_of("train").unwrap();
    assert!(!workspace.agents.live.contains_key(&planner));
    assert!(was_told(
        &workspace,
        data,
        "Move the pipeline into notebooks/data.ipynb"
    ));
    assert!(
        !workspace
            .agents
            .held
            .contains(manifest.task_of("notes").unwrap())
    );
    assert_eq!(status_of(&workspace, &manifest, "train"), Status::Stale);
    workspace.tick();
    assert_eq!(
        status_of(&workspace, &manifest, "train"),
        Status::Stale,
        "it waits while the redone work is not checked"
    );

    set_status(&root, &manifest, "data", Status::Done);
    workspace.reload();
    workspace.tick();
    assert_eq!(status_of(&workspace, &manifest, "train"), Status::Implement);
    assert!(was_told(
        &workspace,
        train,
        "after a change to the workflow"
    ));
}

/// git's output; empty when it fails, as `git log` does before the first commit.
fn git(root: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn an_approved_revision_is_committed_under_its_name_on_a_following_tick() {
    let (_folder, mut workspace, _) = project();
    let root = workspace.root.clone();
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "user.email", "test@example.org"]);
    git(&root, &["config", "user.name", "Test"]);
    assert!(workspace.request_revision("Use notebooks"));
    let planner = workspace.selection.card.clone().unwrap();
    let draft = revision::propose_revision(&root, &planner, &redo_data()).unwrap();
    let applied = revision::approve_revision(&root, &planner, &draft).unwrap();
    workspace.revision_approved(&planner, &applied);
    let started = std::time::Instant::now();
    loop {
        workspace.tick();
        let subjects = git(&root, &["log", "--format=%s"]);
        if subjects
            .lines()
            .any(|subject| subject == "Approve workflow revision 2")
        {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "no commit for the revision: {subjects}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let tracked = git(&root, &["ls-files"]);
    assert!(tracked.contains(".rlab/workflow.json"), "{tracked}");
}
