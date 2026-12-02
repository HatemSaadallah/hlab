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
fn an_agent_cannot_claim_hlab_records_or_files_outside_the_project() {
    let (dir, task) = project_with_task();
    let files = [".hlab/hlab.toml", "../elsewhere.txt", "missing.txt"].map(String::from);
    let problems =
        crate::workflow::record_changed_files(dir.path(), &task, "work", &files).unwrap();
    assert_eq!(problems.len(), 3, "{problems:?}");
}

#[test]
fn hlab_records_are_committed_including_the_move_out_of_research() {
    let (dir, _) = project_with_task();
    let root = dir.path();
    std::fs::write(root.join(".gitignore"), ".hlab/state/\n").unwrap();
    std::fs::create_dir_all(root.join("research")).unwrap();
    std::fs::write(root.join("research/hlab.toml"), "old").unwrap();
    git(root, &["add", "research/hlab.toml"]).unwrap();
    git(root, &["commit", "-q", "-m", "old layout"]).unwrap();
    std::fs::remove_file(root.join("research/hlab.toml")).unwrap();
    assert!(super::super::commit_records(root).unwrap().is_some());
    let committed = git(root, &["show", "--name-status", "--format=", "HEAD"]).unwrap();
    assert!(committed.contains("D\tresearch/hlab.toml"), "{committed}");
    assert!(committed.contains(".hlab/hlab.toml"), "{committed}");
    assert_eq!(super::super::commit_records(root).unwrap(), None);
}

#[test]
fn earlier_revisions_of_the_workflow_are_committed_with_hlab_records() {
    let (dir, _) = project_with_task();
    let root = dir.path();
    std::fs::write(root.join(".gitignore"), ".hlab/state/\n").unwrap();
    let history = crate::project::layout::workflow_history_dir(root);
    std::fs::create_dir_all(&history).unwrap();
    std::fs::write(history.join("workflow-f0001-r1.json"), "{}").unwrap();
    assert!(super::super::commit_records(root).unwrap().is_some());
    let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert!(
        committed.contains(".hlab/workflow-history/workflow-f0001-r1.json"),
        "{committed}"
    );
}

#[test]
fn uncommitted_task_outputs_are_detected_without_tracking_hlab_cards() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    assert!(super::super::uncommitted_cards(root).unwrap().is_empty());
    write(root, "src/feature.py", "x = 1\n");
    crate::workflow::record_changed_files(root, &task, "work", &["src/feature.py".into()]).unwrap();
    let project = Project::load(root).unwrap();
    let paths = task_paths(&project, &task).unwrap();
    assert!(has_uncommitted_paths(root, &paths).unwrap());
    commit_task(&project, &task, "Finish task").unwrap();
    assert!(!has_uncommitted_paths(root, &paths).unwrap());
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
fn hlab_metadata_and_raw_runs_stay_out_of_task_commits() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    let run = format!("research/experiments/{task}/runs/r3");
    for file in [
        "env.json",
        "exit_code",
        "metrics.jsonl",
        "fingerprint.json",
        "training_audit.json",
    ] {
        write(root, &format!("{run}/{file}"), "{}");
    }
    write(
        root,
        &format!("research/experiments/{task}/result.md"),
        "summary",
    );
    let project = Project::load(root).unwrap();
    let commit = commit_task(&project, &task, "Finish step").unwrap();
    assert!(commit.hash.is_some());
    let committed = committed_files(root);
    assert!(
        committed.contains(&format!("research/experiments/{task}/result.md")),
        "{committed}"
    );
    assert!(!committed.contains("/runs/"), "{committed}");
    assert!(!committed.contains(".hlab/"), "{committed}");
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
    write(root, ".gitignore", "*.log\n.hlab/\nresearch/experiments/*/runs/\n");
    let exp = format!("research/experiments/{task}");
    write(root, &format!("{exp}/result.md"), "ok\n");
    write(root, &format!("{exp}/train.log"), "lines");
    let project = Project::load(root).unwrap();
    commit_task(&project, &task, "Finish substep").unwrap();
    let committed = committed_files(root);
    assert!(committed.contains(&format!("{exp}/result.md")), "{committed}");
    assert!(!committed.contains("train.log"), "{committed}");
}

#[test]
fn model_weights_stay_out_of_a_task_commit_whatever_their_size() {
    let (dir, task) = project_with_task();
    let root = dir.path();
    let exp = format!("research/experiments/{task}");
    write(root, &format!("{exp}/result.md"), "0\n");
    let weights = ["best.pt", "epoch=3.ckpt", "last.PTH", "model.safetensors"];
    for file in weights {
        write(root, &format!("{exp}/{file}"), "small");
    }
    let project = Project::load(root).unwrap();
    let commit = commit_task(&project, &task, "Finish substep").unwrap();
    let expected: Vec<String> = weights.iter().map(|file| format!("{exp}/{file}")).collect();
    assert_eq!(commit.left_out, expected);
    let committed = committed_files(root);
    assert!(committed.contains("result.md"), "{committed}");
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
fn commit_tasks_bundles_multiple_substeps_into_one_milestone_commit() {
    let (dir, first) = project_with_task();
    let root = dir.path();
    let second = crate::project::scaffold::new_card(root, Kind::Feature, "Second", None)
        .unwrap()
        .meta
        .id;
    write(root, "src/part1.py", "a = 1\n");
    write(root, "src/part2.py", "b = 2\n");
    crate::workflow::record_changed_files(root, &first, "work", &["src/part1.py".into()]).unwrap();
    crate::workflow::record_changed_files(root, &second, "work", &["src/part2.py".into()]).unwrap();
    let project = Project::load(root).unwrap();
    let commit = commit_tasks(&project, &[first, second], "Finish step: Core work").unwrap();
    assert!(commit.hash.is_some());
    let committed = committed_files(root);
    assert!(committed.contains("src/part1.py"), "{committed}");
    assert!(committed.contains("src/part2.py"), "{committed}");
    assert!(!committed.contains(".hlab/"), "{committed}");
}
