use super::*;
use crate::commands::git::testing::{git_in, repo, repo_with_remote};

#[test]
fn commit_needs_a_message_and_something_to_commit() {
    let dir = repo();
    assert_eq!(
        commit(dir.path(), "  ").unwrap_err(),
        "Write a commit message first."
    );
    assert_eq!(
        commit(dir.path(), "Tidy").unwrap_err(),
        "There is nothing to commit."
    );
}

#[test]
fn commit_takes_only_what_is_staged_and_logs_the_decision() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(root.join("a.py"), "a\n").unwrap();
    std::fs::write(root.join("b.py"), "b\n").unwrap();
    stage(root, &["a.py".to_string()]).unwrap();
    let (hash, note) = commit(root, "Add a").unwrap();
    assert_eq!(note, format!("Committed {hash}."));
    let left: Vec<String> = git::status(root)
        .unwrap()
        .changes
        .into_iter()
        .map(|c| c.path)
        .collect();
    assert!(left.contains(&"b.py".to_string()) && !left.contains(&"a.py".to_string()));
    let log = std::fs::read_to_string(decisions::path(root)).unwrap();
    assert!(log.contains(&format!("Committed {hash}: Add a")), "{log}");
}

#[test]
fn commit_with_nothing_staged_takes_everything() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(root.join("a.py"), "a\n").unwrap();
    commit(root, "Add a").unwrap();
    let left = git::status(root).unwrap().changes;
    assert!(left.iter().all(|change| change.path != "a.py"), "{left:?}");
}

#[test]
fn discarding_a_new_file_deletes_it_and_a_changed_one_restores_it() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(root.join("scratch.py"), "x\n").unwrap();
    assert_eq!(discard(root, "scratch.py").unwrap(), "Deleted scratch.py.");
    assert!(!root.join("scratch.py").exists());
    std::fs::write(root.join("README.md"), "changed\n").unwrap();
    discard(root, "README.md").unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("README.md")).unwrap(),
        "# test\n"
    );
    assert!(
        discard(root, "README.md")
            .unwrap_err()
            .contains("no changes")
    );
}

#[test]
fn sync_publishes_the_branch_first_then_keeps_it_in_step() {
    let (dir, _remote) = repo_with_remote();
    let root = dir.path();
    assert!(sync(root).unwrap().starts_with("Published the branch"));
    std::fs::write(root.join("a.py"), "a\n").unwrap();
    let (hash, _) = commit(root, "Add a").unwrap();
    assert_eq!(git::status(root).unwrap().ahead, 1);
    assert_eq!(sync(root).unwrap(), "Synced with the remote.");
    assert_eq!(git::status(root).unwrap().ahead, 0);
    std::fs::write(root.join("b.py"), "b\n").unwrap();
    let synced = commit_and_sync(root, "Add b").unwrap();
    assert!(synced.contains("synced"), "{synced}");
    assert!(!hash.is_empty());
}

#[test]
fn fetch_and_pull_count_what_came_from_the_remote() {
    let (dir, remote) = repo_with_remote();
    let root = dir.path();
    sync(root).unwrap();
    let other = tempfile::tempdir().unwrap();
    git_in(
        other.path(),
        &["clone", "-q", &remote.path().display().to_string(), "."],
    );
    git_in(other.path(), &["config", "user.email", "other@example.com"]);
    git_in(other.path(), &["config", "user.name", "Other"]);
    std::fs::write(other.path().join("c.py"), "c\n").unwrap();
    git_in(other.path(), &["add", "c.py"]);
    git_in(other.path(), &["commit", "-q", "-m", "Add c"]);
    git_in(other.path(), &["push", "-q"]);
    assert_eq!(fetch(root).unwrap(), fetched_note(1));
    assert_eq!(pull(root).unwrap(), "Pulled 1 commit.");
    assert!(root.join("c.py").exists());
}

/// A second clone of `remote` that pushes `count` new commits to it.
fn push_from_elsewhere(remote: &tempfile::TempDir, count: usize) {
    let other = tempfile::tempdir().unwrap();
    let url = remote.path().display().to_string();
    git_in(other.path(), &["clone", "-q", &url, "."]);
    git_in(other.path(), &["config", "user.email", "other@example.com"]);
    git_in(other.path(), &["config", "user.name", "Other"]);
    for n in 0..count {
        let file = format!("c{n}.py");
        std::fs::write(other.path().join(&file), "c\n").unwrap();
        git_in(other.path(), &["add", &file]);
        git_in(other.path(), &["commit", "-q", "-m", "Add c"]);
    }
    git_in(other.path(), &["push", "-q"]);
}

#[test]
fn pull_counts_commits_it_fetched_itself() {
    let (dir, remote) = repo_with_remote();
    let root = dir.path();
    sync(root).unwrap();
    push_from_elsewhere(&remote, 2);
    assert_eq!(pull(root).unwrap(), "Pulled 2 commits.");
    assert_eq!(
        pull(root).unwrap(),
        "Pulled; nothing was new on the remote."
    );
}

#[test]
fn discarding_a_staged_new_file_deletes_it() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(root.join("notes.md"), "draft\n").unwrap();
    stage(root, &["notes.md".to_string()]).unwrap();
    assert_eq!(discard(root, "notes.md").unwrap(), "Deleted notes.md.");
    assert!(!root.join("notes.md").exists());
}

#[test]
fn discarding_a_staged_rename_brings_back_the_old_name() {
    let dir = repo();
    let root = dir.path();
    git_in(root, &["mv", "README.md", "INTRO.md"]);
    assert_eq!(
        discard(root, "INTRO.md").unwrap(),
        "Undid the rename: README.md is back."
    );
    assert!(root.join("README.md").exists());
    assert!(!root.join("INTRO.md").exists());
}

#[test]
fn commit_all_leaves_large_files_out_and_says_which() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(root.join("train.py"), "x\n").unwrap();
    let checkpoint = std::fs::File::create(root.join("model.pt")).unwrap();
    checkpoint.set_len(git::LARGE_FILE_BYTES + 1).unwrap();
    let (hash, note) = commit(root, "Train").unwrap();
    assert!(note.starts_with(&format!(
        "Committed {hash}. Left 1 file over 20 MB out (model.pt)"
    )));
    let committed = git::status(root).unwrap().changes;
    let left: Vec<&str> = committed.iter().map(|c| c.path.as_str()).collect();
    assert!(
        left.contains(&"model.pt") && !left.contains(&"train.py"),
        "{left:?}"
    );
}

#[test]
fn after_a_commit_only_rlab_records_are_left_so_there_is_nothing_to_commit() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(root.join("train.py"), "x\n").unwrap();
    commit(root, "Train").unwrap();
    let changes = git::status(root).unwrap().changes;
    assert_eq!(
        crate::commands::git::changes::commit_scope(root, &changes),
        crate::commands::git::changes::CommitScope::OnlyRecords { records: 1 }
    );
    assert_eq!(
        commit(root, "Again").unwrap_err(),
        "Only Assay's records changed; Assay commits them as substeps finish."
    );
}

#[test]
fn publishing_needs_a_first_commit() {
    let dir = tempfile::tempdir().unwrap();
    git_in(dir.path(), &["init", "-q", "-b", "main"]);
    let refused = publish(dir.path(), "lpl", false).unwrap_err();
    assert!(refused.starts_with("Commit your files first"), "{refused}");
}

#[test]
fn a_remote_can_be_connected_changed_and_removed() {
    let dir = repo();
    let root = dir.path();
    assert!(
        connect(root, " git@github.com:me/lpl.git ")
            .unwrap()
            .starts_with("Connected to git@github.com:me/lpl.git.")
    );
    change_remote(root, "git@github.com:me/other.git").unwrap();
    assert_eq!(
        git::remote_url(root).unwrap().as_deref(),
        Some("git@github.com:me/other.git")
    );
    remove_remote(root).unwrap();
    assert_eq!(git::remote_url(root).unwrap(), None);
    assert!(
        connect(root, "not a url")
            .unwrap_err()
            .starts_with("Enter a repository URL")
    );
}

#[test]
fn a_listed_repository_connects_with_its_git_url() {
    let repo = github::RemoteRepo {
        name_with_owner: "me/lpl".into(),
        is_private: true,
        url: "https://github.com/me/lpl".into(),
    };
    assert_eq!(clone_url(&repo), "https://github.com/me/lpl.git");
}

#[test]
fn publishing_checks_the_name_before_asking_github() {
    let dir = repo();
    assert!(
        publish(dir.path(), "my project", false)
            .unwrap_err()
            .contains("spaces")
    );
}

#[test]
fn automation_settings_are_saved_to_the_project() {
    let dir = repo();
    save_automation(dir.path(), false, true).unwrap();
    let saved = settings::load_git(dir.path()).unwrap();
    assert!(!saved.auto_commit && saved.auto_push);
}

#[test]
fn a_nested_project_refuses_to_commit_files_staged_outside_it() {
    let dir = repo();
    let outer = dir.path();
    let project = outer.join("projects/lpl");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(outer.join("sibling.txt"), "not this project's\n").unwrap();
    std::fs::write(project.join("train.py"), "x = 1\n").unwrap();
    git_in(outer, &["add", "sibling.txt", "projects/lpl/train.py"]);
    let refused = commit(&project, "Add train").unwrap_err();
    assert!(refused.contains("sibling.txt"), "{refused}");
    // Nothing was committed: the sibling is still only staged.
    let log = std::process::Command::new("git")
        .args(["log", "--oneline"])
        .current_dir(outer)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&log.stdout).lines().count(), 1);
}
