use super::*;

#[test]
fn porcelain_status_is_parsed() {
    let text = "## main...origin/main [ahead 2, behind 1]\0M  src/a.py\0 M research/cards/e1.md\0?? notes.txt\0R  new.py\0old.py\0";
    let status = parse_status(text);
    assert_eq!(status.branch, "main");
    assert_eq!(status.upstream.as_deref(), Some("origin/main"));
    assert_eq!((status.ahead, status.behind), (2, 1));
    assert_eq!(status.changes.len(), 4);
    assert!(status.changes[0].staged());
    assert!(!status.changes[1].staged());
    assert!(status.changes[2].untracked());
    assert_eq!(status.changes[3].path, "new.py");
    assert_eq!(status.changes[3].original.as_deref(), Some("old.py"));
    assert_eq!(status.changes[3].describe(), "renamed");
}

#[test]
fn new_repository_branch_is_read() {
    let status = parse_status("## No commits yet on main\0?? a.txt\0");
    assert_eq!(status.branch, "main");
    assert!(status.upstream.is_none());
}

/// A repository with one commit holding `a.txt`.
fn committed_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_if_needed(root).unwrap();
    git(root, &["config", "user.email", "test@example.com"]).unwrap();
    git(root, &["config", "user.name", "Test"]).unwrap();
    std::fs::write(root.join("a.txt"), "a\n").unwrap();
    stage(root, "a.txt").unwrap();
    commit(root, "Add a").unwrap();
    dir
}

#[test]
fn a_file_with_an_accented_name_can_be_staged_diffed_and_discarded() {
    let dir = committed_repo();
    let root = dir.path();
    std::fs::create_dir_all(root.join("données")).unwrap();
    std::fs::write(root.join("données/é.txt"), "bonjour\n").unwrap();
    let change = status(root).unwrap().changes.remove(0);
    assert_eq!(change.path, "données/é.txt");
    assert_eq!(diff(root, &change).unwrap(), "+bonjour");
    stage(root, &change.path).unwrap();
    let staged = status(root).unwrap().changes.remove(0);
    assert!(staged.staged(), "{staged:?}");
    unstage(root, &staged.path).unwrap();
    let untracked = status(root).unwrap().changes.remove(0);
    discard(root, &untracked).unwrap();
    assert!(!root.join("données/é.txt").exists());
}

#[test]
fn discarding_a_staged_rename_brings_the_old_name_back() {
    let dir = committed_repo();
    let root = dir.path();
    git(root, &["mv", "a.txt", "b.txt"]).unwrap();
    let rename = status(root).unwrap().changes.remove(0);
    assert_eq!(rename.describe(), "renamed");
    assert_eq!(rename.original.as_deref(), Some("a.txt"));
    discard(root, &rename).unwrap();
    assert!(root.join("a.txt").exists());
    assert!(!root.join("b.txt").exists());
    assert!(status(root).unwrap().changes.is_empty());
}

#[test]
fn a_staged_new_file_is_new_in_the_index() {
    let dir = committed_repo();
    let root = dir.path();
    std::fs::write(root.join("n.txt"), "n\n").unwrap();
    stage(root, "n.txt").unwrap();
    let added = status(root).unwrap().changes.remove(0);
    assert!(added.new_in_index());
    std::fs::write(root.join("a.txt"), "changed\n").unwrap();
    stage(root, "a.txt").unwrap();
    let changes = status(root).unwrap().changes;
    let modified = changes
        .iter()
        .find(|change| change.path == "a.txt")
        .unwrap();
    assert!(!modified.new_in_index());
}

#[test]
fn a_project_inside_a_larger_repository_sees_only_its_own_files() {
    let dir = committed_repo();
    let outer = dir.path();
    let project = outer.join("projects/lpl");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(outer.join("elsewhere.txt"), "not mine\n").unwrap();
    std::fs::write(project.join("train.py"), "x = 1\n").unwrap();
    assert_eq!(prefix(&project).unwrap(), "projects/lpl/");
    let changes = status(&project).unwrap().changes;
    let paths: Vec<&str> = changes.iter().map(|change| change.path.as_str()).collect();
    assert_eq!(paths, ["train.py"]);
    stage(&project, "train.py").unwrap();
    assert!(status(&project).unwrap().changes[0].staged());
    unstage(&project, "train.py").unwrap();
    commit_everything(&project, "Add train").unwrap();
    let outside = status(outer).unwrap().changes;
    assert_eq!(outside.len(), 1, "{outside:?}");
    assert_eq!(outside[0].path, "elsewhere.txt");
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
        commit_shared_config(root, "Update Assay settings")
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

#[test]
fn a_file_with_an_accented_name_is_committed_by_name() {
    let dir = committed_repo();
    let root = dir.path();
    std::fs::write(root.join("café.py"), "x = 1\n").unwrap();
    let hash = commit_only(root, &["café.py".to_string()], "Add café").unwrap();
    assert!(hash.is_some());
    let tracked = git(root, &["ls-files", "-z"]).unwrap();
    assert!(
        tracked.split('\0').any(|path| path == "café.py"),
        "{tracked:?}"
    );
}

#[test]
fn files_staged_outside_a_nested_project_are_found() {
    let dir = committed_repo();
    let outer = dir.path();
    let project = outer.join("projects/lpl");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(outer.join("sibling.txt"), "not mine\n").unwrap();
    std::fs::write(project.join("train.py"), "x = 1\n").unwrap();
    git(outer, &["add", "sibling.txt", "projects/lpl/train.py"]).unwrap();
    assert_eq!(staged_outside(&project).unwrap(), ["sibling.txt"]);
    assert!(staged_outside(outer).unwrap().is_empty());
}
