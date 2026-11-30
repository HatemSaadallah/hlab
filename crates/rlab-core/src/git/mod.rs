//! Git for the open project, through the `git` command so the user's own config,
//! identity, hooks and credentials apply unchanged.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{Error, Result};

mod changed;
pub mod github;
mod records;
mod remote;
mod status;
mod task;
pub use changed::changed_since;
pub use records::{
    commit_approved_revision, commit_records, uncommitted_cards, uncommitted_traces,
};
pub use remote::{create_github_repo, fetch, pull, push, remote_url, set_remote, sync};
pub use status::{FileChange, Status, parse_status, prefix, staged_outside, status, top_level};
pub use task::{
    LARGE_FILE_BYTES, TaskCommit, WEIGHT_EXTENSIONS, commit_dropped_task, commit_task,
    commit_tasks, dropped_task_paths, has_uncommitted_paths, left_out_of_commits, task_paths,
    tasks_paths,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub subject: String,
    pub author: String,
    pub when: String,
    /// When it was committed, in Unix seconds.
    pub time: i64,
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        // Never wait on a password prompt nobody can see; fail and say so instead.
        .env("GIT_TERMINAL_PROMPT", "0")
        // Reading the status must not take the index lock to refresh it: the Git tab reads
        // often, and an agent's own commit would then fail on "index.lock exists".
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(Error::io(&PathBuf::from("git")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Config(format!(
            "git {}: {}",
            args.join(" "),
            stderr.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn is_repo(root: &Path) -> bool {
    git(root, &["rev-parse", "--is-inside-work-tree"]).is_ok_and(|out| out.trim() == "true")
}

/// `git init` with `main` as the first branch, unless the folder is already in a repository.
pub fn init_if_needed(root: &Path) -> Result<bool> {
    if is_repo(root) {
        return Ok(false);
    }
    git(root, &["init", "-q", "-b", "main"])?;
    Ok(true)
}

/// The diff of one file: staged and unstaged changes, or the whole file if untracked.
pub fn diff(root: &Path, change: &FileChange) -> Result<String> {
    if change.untracked() {
        let path = root.join(&change.path);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| "(binary or unreadable file)".to_string());
        return Ok(text
            .lines()
            .map(|line| format!("+{line}"))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    // A rename shows as one, not as a new file, when both of its paths are named.
    let mut staged = vec!["diff", "--cached", "-M", "--"];
    staged.extend(change.original.as_deref());
    staged.push(&change.path);
    let staged = git(root, &staged)?;
    let unstaged = git(root, &["diff", "--", &change.path])?;
    Ok(format!("{staged}{unstaged}"))
}

pub fn stage(root: &Path, path: &str) -> Result<()> {
    git(root, &["add", "--", path]).map(|_| ())
}

pub fn unstage(root: &Path, path: &str) -> Result<()> {
    // `git restore --staged` fails before the first commit; `rm --cached` works then.
    if git(root, &["rev-parse", "--verify", "HEAD"]).is_err() {
        return git(root, &["rm", "--cached", "-q", "--", path]).map(|_| ());
    }
    git(root, &["restore", "--staged", "--", path]).map(|_| ())
}

pub fn commit(root: &Path, message: &str) -> Result<String> {
    let message = without_ai_coauthors(message);
    git(root, &["commit", "-q", "-m", &message])?;
    git(root, &["log", "-1", "--format=%h"]).map(|hash| hash.trim().to_string())
}

/// Drop `Co-Authored-By` lines that credit Claude, Anthropic or another AI.
pub fn without_ai_coauthors(message: &str) -> String {
    let kept: Vec<&str> = message
        .lines()
        .filter(|line| {
            let lower = line.to_lowercase();
            let coauthor = lower.trim_start().starts_with("co-authored-by:");
            let ai = [
                "claude",
                "anthropic",
                "codex",
                "openai",
                "copilot",
                "gemini",
            ]
            .iter()
            .any(|name| lower.contains(name));
            !(coauthor && ai)
        })
        .collect();
    kept.join("\n").trim_end().to_string()
}

/// A `commit-msg` hook that removes AI co-author lines from every commit, whoever
/// makes it. An existing hook is left alone.
pub const COMMIT_MSG_HOOK: &str = "#!/bin/sh\n# Installed by rlab: commits never credit an AI as co-author.\nsed -i -E '/^[[:space:]]*[Cc]o-[Aa]uthored-[Bb]y:.*([Cc]laude|[Aa]nthropic|[Cc]odex|[Oo]pen[Aa][Ii]|[Cc]opilot|[Gg]emini)/d' \"$1\"\n";

pub fn install_commit_hook(root: &Path) -> Result<bool> {
    let dir = git(root, &["rev-parse", "--git-path", "hooks"])?;
    let hooks = root.join(dir.trim());
    let hook = hooks.join("commit-msg");
    if hook.exists() {
        return Ok(false);
    }
    crate::util::fs::create_dir_all(&hooks)?;
    crate::util::fs::write_atomic(&hook, COMMIT_MSG_HOOK)?;
    make_executable(&hook)?;
    Ok(true)
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(Error::io(path))
}

/// Git for Windows runs hooks through its own shell and ignores the executable bit.
#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<()> {
    Ok(())
}

/// Project files that hold its shared configuration: committed so every machine and
/// collaborator gets the same playbooks, checkers, rules, targets and agent settings.
pub const SHARED_CONFIG: [&str; 10] = [
    ".rlab/rlab.toml",
    "research/targets.toml",
    ".rlab/playbooks",
    ".rlab/checkers",
    "research/data.toml",
    "research/program.md",
    "research/decks",
    ".claude/skills/project-rules",
    "AGENTS.md",
    ".gitignore",
];

/// Stage the shared configuration files that exist and commit them, if anything changed.
/// Returns the new commit's hash, or `None` when there was nothing to commit.
pub fn commit_shared_config(root: &Path, message: &str) -> Result<Option<String>> {
    let present: Vec<&str> = SHARED_CONFIG
        .iter()
        .copied()
        .filter(|path| root.join(path).exists())
        .collect();
    if present.is_empty() {
        return Ok(None);
    }
    let mut args = vec!["add", "--"];
    args.extend(present.iter().copied());
    git(root, &args)?;
    let staged = git(root, &["diff", "--cached", "--name-only"])?;
    if staged.trim().is_empty() {
        return Ok(None);
    }
    commit(root, message).map(Some)
}

/// Stage everything in the project folder and commit: for the first commit of a project
/// Assay just created. Files outside it, in an enclosing repository, are left alone.
pub fn commit_everything(root: &Path, message: &str) -> Result<String> {
    git(root, &["add", "-A", "--", "."])?;
    commit(root, message)
}

/// Commit exactly `paths` (additions, changes and removals), leaving anything else as it
/// is. Returns the commit's hash, or `None` when none of them changed.
pub fn commit_only(root: &Path, paths: &[String], message: &str) -> Result<Option<String>> {
    records::commit_paths(root, paths, &without_ai_coauthors(message))
}

/// The commit the branch is on, or `None` before the first commit.
pub fn head(root: &Path) -> Option<String> {
    git(root, &["rev-parse", "--verify", "-q", "HEAD"])
        .ok()
        .map(|hash| hash.trim().to_string())
}

/// How many commits `to` has that `from` does not (all of them when `from` is `None`).
pub fn commits_between(root: &Path, from: Option<&str>, to: &str) -> Result<u32> {
    let range = from.map_or_else(|| to.to_string(), |from| format!("{from}..{to}"));
    let count = git(root, &["rev-list", "--count", &range])?;
    Ok(count.trim().parse().unwrap_or(0))
}

/// Whether git knows who the user is, so commits can be made in their name.
pub fn has_identity(root: &Path) -> bool {
    git(root, &["config", "user.email"]).is_ok_and(|email| !email.trim().is_empty())
}

pub fn log(root: &Path, count: usize) -> Result<Vec<Commit>> {
    let text = match git(
        root,
        &[
            "log",
            &format!("-{count}"),
            "--format=%h%x1f%s%x1f%an%x1f%cr%x1f%ct",
        ],
    ) {
        Ok(text) => text,
        // A repository without commits has no log yet.
        Err(_) => return Ok(Vec::new()),
    };
    Ok(text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\u{1f}');
            Some(Commit {
                hash: fields.next()?.to_string(),
                subject: fields.next()?.to_string(),
                author: fields.next()?.to_string(),
                when: fields.next()?.to_string(),
                time: fields.next()?.trim().parse().ok()?,
            })
        })
        .collect())
}

/// Throw away the local changes to `path`: restore a tracked file to the last commit, or
/// delete an untracked one. A new file that is only staged is removed (the last commit
/// does not have it), and a rename is undone on both sides: the old name comes back and
/// the new one goes.
pub fn discard(root: &Path, change: &FileChange) -> Result<()> {
    if change.untracked() {
        let path = root.join(&change.path);
        return std::fs::remove_file(&path).map_err(Error::io(&path));
    }
    let mut args = vec!["restore", "--staged", "--worktree", "--source=HEAD", "--"];
    args.extend(change.original.as_deref());
    args.push(&change.path);
    git(root, &args).map(|_| ())
}

#[cfg(test)]
mod tests;
