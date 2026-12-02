//! Real repositories in temporary folders for the tests: one with a first commit, and one
//! whose `origin` is a bare repository next to it, so syncing needs no network.

use std::path::Path;
use std::process::Command;

pub fn git_in(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git_in(root, &["init", "-q", "-b", "main"]);
    git_in(root, &["config", "user.email", "test@example.com"]);
    git_in(root, &["config", "user.name", "Test"]);
    git_in(root, &["config", "commit.gpgsign", "false"]);
    std::fs::write(root.join("README.md"), "# test\n").unwrap();
    git_in(root, &["add", "README.md"]);
    git_in(root, &["commit", "-q", "-m", "Start"]);
    dir
}

/// A repository and the bare one it uses as `origin` (not pushed to yet).
pub fn repo_with_remote() -> (tempfile::TempDir, tempfile::TempDir) {
    let dir = repo();
    let remote = tempfile::tempdir().unwrap();
    git_in(remote.path(), &["init", "-q", "--bare", "-b", "main"]);
    let url = remote.path().display().to_string();
    git_in(dir.path(), &["remote", "add", "origin", &url]);
    (dir, remote)
}
