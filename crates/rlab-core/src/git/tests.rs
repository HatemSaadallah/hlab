use super::*;

#[test]
fn porcelain_status_is_parsed() {
    let text = "## main...origin/main [ahead 2, behind 1]\nM  src/a.py\n M research/cards/e1.md\n?? notes.txt\nR  old.py -> new.py\n";
    let status = parse_status(text);
    assert_eq!(status.branch, "main");
    assert_eq!(status.upstream.as_deref(), Some("origin/main"));
    assert_eq!((status.ahead, status.behind), (2, 1));
    assert_eq!(status.changes.len(), 4);
    assert!(status.changes[0].staged());
    assert!(!status.changes[1].staged());
    assert!(status.changes[2].untracked());
    assert_eq!(status.changes[3].path, "new.py");
    assert_eq!(status.changes[3].describe(), "renamed");
}

#[test]
fn new_repository_branch_is_read() {
    let status = parse_status("## No commits yet on main\n?? a.txt\n");
    assert_eq!(status.branch, "main");
    assert!(status.upstream.is_none());
}

#[test]
fn stage_commit_and_log_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(init_if_needed(root).unwrap());
    git(root, &["config", "user.email", "test@example.com"]).unwrap();
    git(root, &["config", "user.name", "Test"]).unwrap();
    std::fs::write(root.join("a.txt"), "hello\n").unwrap();
    assert!(status(root).unwrap().changes[0].untracked());
    stage(root, "a.txt").unwrap();
    assert!(status(root).unwrap().changes[0].staged());
    unstage(root, "a.txt").unwrap();
    assert!(status(root).unwrap().changes[0].untracked());
    stage(root, "a.txt").unwrap();
    commit(root, "Add a").unwrap();
    assert!(status(root).unwrap().changes.is_empty());
    let commits = log(root, 5).unwrap();
    assert_eq!(commits[0].subject, "Add a");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!((now - commits[0].time).abs() < 120, "{}", commits[0].time);
    assert!(!init_if_needed(root).unwrap());
}

#[test]
fn shared_config_is_committed_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_if_needed(root).unwrap();
    git(root, &["config", "user.email", "test@example.com"]).unwrap();
    git(root, &["config", "user.name", "Test"]).unwrap();
    std::fs::create_dir_all(root.join(".rlab")).unwrap();
    std::fs::write(root.join(".rlab/rlab.toml"), "[agents]\n").unwrap();
    std::fs::write(root.join("scratch.py"), "x = 1\n").unwrap();
    assert!(
        commit_shared_config(root, "Update rlab settings")
            .unwrap()
            .is_some()
    );
    let status = status(root).unwrap();
    assert_eq!(status.changes.len(), 1);
    assert_eq!(status.changes[0].path, "scratch.py");
    assert!(commit_shared_config(root, "again").unwrap().is_none());
}

#[test]
fn ai_coauthor_lines_are_removed_and_human_ones_kept() {
    let message = "Add loader\n\nCo-Authored-By: Claude <noreply@anthropic.com>\nCo-authored-by: Sam <sam@example.com>";
    let cleaned = without_ai_coauthors(message);
    assert!(!cleaned.contains("Claude"));
    assert!(cleaned.contains("Sam"));
}

#[test]
fn commit_hook_strips_ai_coauthor_from_any_commit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_if_needed(root).unwrap();
    git(root, &["config", "user.email", "test@example.com"]).unwrap();
    git(root, &["config", "user.name", "Test"]).unwrap();
    assert!(install_commit_hook(root).unwrap());
    std::fs::write(root.join("a.txt"), "x\n").unwrap();
    stage(root, "a.txt").unwrap();
    git(
        root,
        &[
            "commit",
            "-q",
            "-m",
            "Add a\n\nCo-Authored-By: Claude <noreply@anthropic.com>",
        ],
    )
    .unwrap();
    let body = git(root, &["log", "-1", "--format=%B"]).unwrap();
    assert!(!body.contains("Claude"), "hook left: {body}");
}
