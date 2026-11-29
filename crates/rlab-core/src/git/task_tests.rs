//! Committing one finished task: what goes into its commit and what stays out.

use super::*;
use crate::project::trace::{self, TraceEvent};
use crate::types::Kind;

fn project_with_task() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]).unwrap();
    git(root, &["config", "user.email", "test@example.org"]).unwrap();
    git(root, &["config", "user.name", "Test"]).unwrap();
    crate::project::scaffold::init(root, None).unwrap();
    let card =
        crate::project::scaffold::new_card(root, Kind::Feature, "Write notes", None).unwrap();
    (dir, card.meta.id)
}

#[test]
fn a_task_commit_holds_only_that_tasks_files() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    std::fs::write(root.join("notes.md"), "mine").unwrap();
    std::fs::write(root.join("other-agent.py"), "half done").unwrap();
    let project = Project::load(root).unwrap();
    let produced = TraceKind::FileProduced {
        path: root.join("notes.md").to_string_lossy().into_owned(),
        sha256: String::new(),
    };
    trace::append(
        &project.trace_path(&task),
        &TraceEvent::now(&task, "work", produced),
    )
    .unwrap();
    let project = Project::load(root).unwrap();
    let hash = commit_task(&project, &task, "Finish substep: Write notes")
        .unwrap()
        .hash;
    assert!(hash.is_some());
    let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert!(
        committed.lines().any(|file| file == "notes.md"),
        "{committed}"
    );
    assert!(!committed.contains("other-agent.py"));
}

#[test]
fn a_checkpoint_the_task_wrote_stays_out_of_its_commit() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    std::fs::write(root.join("notes.md"), "mine").unwrap();
    let checkpoint = std::fs::File::create(root.join("model.pt")).unwrap();
    checkpoint.set_len(LARGE_FILE_BYTES + 1).unwrap();
    let project = Project::load(root).unwrap();
    for file in ["notes.md", "model.pt"] {
        let produced = TraceKind::FileProduced {
            path: root.join(file).to_string_lossy().into_owned(),
            sha256: String::new(),
        };
        trace::append(
            &project.trace_path(&task),
            &TraceEvent::now(&task, "work", produced),
        )
        .unwrap();
    }
    let project = Project::load(root).unwrap();
    let commit = commit_task(&project, &task, "Finish substep").unwrap();
    assert!(commit.hash.is_some());
    assert_eq!(commit.left_out, vec!["model.pt".to_string()]);
    let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert!(
        committed.lines().any(|file| file == "notes.md"),
        "{committed}"
    );
    assert!(!committed.contains("model.pt"));
}

#[test]
fn nothing_changed_means_no_commit() {
    let (dir, task) = project_with_task();
    let project = Project::load(dir.path()).unwrap();
    commit_task(&project, &task, "first").unwrap();
    assert_eq!(commit_task(&project, &task, "again").unwrap().hash, None);
}

#[test]
fn files_the_agent_names_are_committed_and_ignored_ones_skipped() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    std::fs::write(root.join(".gitignore"), "data/\n").unwrap();
    std::fs::write(root.join("uv.lock"), "lock").unwrap();
    std::fs::create_dir_all(root.join("figures")).unwrap();
    std::fs::write(root.join("figures/fig1.png"), "png").unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::write(root.join("data/raw.bin"), "big").unwrap();
    let files = ["uv.lock", "figures/", "data/raw.bin"].map(String::from);
    let problems = crate::workflow::record_changed_files(root, &task, "work", &files).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let project = Project::load(root).unwrap();
    assert!(
        commit_task(&project, &task, "Finish substep")
            .unwrap()
            .hash
            .is_some()
    );
    let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert!(committed.contains("uv.lock"));
    assert!(committed.contains("figures/fig1.png"));
    assert!(!committed.contains("data/raw.bin"));
}

#[test]
fn an_agent_cannot_claim_rlab_records_or_files_outside_the_project() {
    let (dir, task) = project_with_task();
    let files = [".rlab/rlab.toml", "../elsewhere.txt", "missing.txt"].map(String::from);
    let problems =
        crate::workflow::record_changed_files(dir.path(), &task, "work", &files).unwrap();
    assert_eq!(problems.len(), 3, "{problems:?}");
}

#[test]
fn rlab_records_are_committed_including_the_move_out_of_research() {
    let (dir, _) = project_with_task();
    let root = dir.path();
    std::fs::create_dir_all(root.join("research")).unwrap();
    std::fs::write(root.join("research/rlab.toml"), "old").unwrap();
    git(root, &["add", "research/rlab.toml"]).unwrap();
    git(root, &["commit", "-q", "-m", "old layout"]).unwrap();
    std::fs::remove_file(root.join("research/rlab.toml")).unwrap();
    assert!(super::super::commit_records(root).unwrap().is_some());
    let committed = git(root, &["show", "--name-status", "--format=", "HEAD"]).unwrap();
    assert!(committed.contains("D\tresearch/rlab.toml"), "{committed}");
    assert!(committed.contains(".rlab/rlab.toml"), "{committed}");
    assert_eq!(super::super::commit_records(root).unwrap(), None);
}

#[test]
fn earlier_revisions_of_the_workflow_are_committed_with_rlab_records() {
    let (dir, _) = project_with_task();
    let root = dir.path();
    let history = crate::project::layout::workflow_history_dir(root);
    std::fs::create_dir_all(&history).unwrap();
    std::fs::write(history.join("workflow-f0001-r1.json"), "{}").unwrap();
    assert!(super::super::commit_records(root).unwrap().is_some());
    let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert!(
        committed.contains(".rlab/workflow-history/workflow-f0001-r1.json"),
        "{committed}"
    );
}

#[test]
fn a_card_with_uncommitted_changes_is_listed() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    assert_eq!(
        super::super::uncommitted_cards(root).unwrap(),
        vec![task.clone()]
    );
    let project = Project::load(root).unwrap();
    commit_task(&project, &task, "Finish substep").unwrap();
    assert!(super::super::uncommitted_cards(root).unwrap().is_empty());
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn committed_files(root: &Path) -> String {
    git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap()
}

#[test]
fn files_a_run_wrote_in_the_tasks_experiment_folder_are_committed_with_it() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    let run = format!("research/experiments/{task}/runs/r3");
    for file in [
        "env.json",
        "exit_code",
        "split_hashes.json",
        "training_audit.json",
    ] {
        write(root, &format!("{run}/{file}"), "{}");
    }
    let project = Project::load(root).unwrap();
    commit_task(&project, &task, "Finish substep").unwrap();
    let committed = committed_files(root);
    assert!(
        committed.contains(&format!("{run}/exit_code")),
        "{committed}"
    );
    assert!(
        committed.contains(&format!("{run}/training_audit.json")),
        "{committed}"
    );
}

#[test]
fn another_tasks_experiment_folder_stays_out_of_a_task_commit() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    write(
        root,
        &format!("research/experiments/{task}/result.md"),
        "mine",
    );
    write(
        root,
        &format!("research/experiments/{task}-b/result.md"),
        "theirs",
    );
    let project = Project::load(root).unwrap();
    commit_task(&project, &task, "Finish substep").unwrap();
    let committed = committed_files(root);
    assert!(
        committed.contains(&format!("{task}/result.md")),
        "{committed}"
    );
    assert!(!committed.contains(&format!("{task}-b/")), "{committed}");
}

#[test]
fn ignored_files_in_the_experiment_folder_stay_out_of_a_task_commit() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    write(root, ".gitignore", "*.log\n");
    let run = format!("research/experiments/{task}/runs/r1");
    write(root, &format!("{run}/exit_code"), "0\n");
    write(root, &format!("{run}/train.log"), "lines");
    let project = Project::load(root).unwrap();
    commit_task(&project, &task, "Finish substep").unwrap();
    let committed = committed_files(root);
    assert!(committed.contains("runs/r1/exit_code"), "{committed}");
    assert!(!committed.contains("train.log"), "{committed}");
}

#[test]
fn model_weights_stay_out_of_a_task_commit_whatever_their_size() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    let run = format!("research/experiments/{task}/runs/r1");
    write(root, &format!("{run}/exit_code"), "0\n");
    let weights = ["best.pt", "epoch=3.ckpt", "last.PTH", "model.safetensors"];
    for file in weights {
        write(root, &format!("{run}/{file}"), "small");
    }
    let project = Project::load(root).unwrap();
    let commit = commit_task(&project, &task, "Finish substep").unwrap();
    let expected: Vec<String> = weights.iter().map(|file| format!("{run}/{file}")).collect();
    assert_eq!(commit.left_out, expected);
    let committed = committed_files(root);
    assert!(committed.contains("exit_code"), "{committed}");
    assert!(!committed.contains("best.pt"), "{committed}");
}

#[test]
fn a_large_file_that_is_not_weights_stays_out_of_a_task_commit() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    let activations = format!("research/experiments/{task}/activations.npy");
    write(root, &activations, "");
    let file = std::fs::File::options()
        .write(true)
        .open(root.join(&activations))
        .unwrap();
    file.set_len(LARGE_FILE_BYTES + 1).unwrap();
    let project = Project::load(root).unwrap();
    let commit = commit_task(&project, &task, "Finish substep").unwrap();
    assert_eq!(commit.left_out, vec![activations]);
}

#[test]
fn a_dropped_task_commit_holds_its_card_trace_and_experiment_folder() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    let run = format!("research/experiments/{task}/runs/r1");
    write(root, &format!("{run}/exit_code"), "1\n");
    let project = Project::load(root).unwrap();
    let commit = commit_dropped_task(&project, &task, "Drop substep").unwrap();
    assert!(commit.hash.is_some());
    let committed = committed_files(root);
    assert!(
        committed.contains(&format!(".rlab/cards/{task}.md")),
        "{committed}"
    );
    assert!(committed.contains("runs/r1/exit_code"), "{committed}");
}

#[test]
fn a_dropped_task_commit_leaves_out_files_it_produced_outside_its_folder() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    // The substep replacing it may be rewriting this file right now.
    write(root, "src/model.py", "half rewritten");
    let files = ["src/model.py".to_string()];
    crate::workflow::record_changed_files(root, &task, "work", &files).unwrap();
    let project = Project::load(root).unwrap();
    commit_dropped_task(&project, &task, "Drop substep").unwrap();
    let committed = committed_files(root);
    assert!(
        committed.contains(&format!(".rlab/traces/{task}.jsonl")),
        "{committed}"
    );
    assert!(!committed.contains("src/model.py"), "{committed}");
}
