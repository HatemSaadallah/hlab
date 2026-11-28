//! Git for the open project, through the `git` command so the user's own config,
//! identity, hooks and credentials apply unchanged.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{Error, Result};

mod changed;
pub mod github;
mod records;
mod remote;
mod task;
pub use changed::changed_since;
pub use records::{commit_records, uncommitted_cards};
pub use remote::{create_github_repo, fetch, pull, push, remote_url, set_remote, sync};
pub use task::{LARGE_FILE_BYTES, TaskCommit, commit_task, task_paths};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    /// Two-letter porcelain code: index state then work-tree state, e.g. "M ", " M", "??".
    pub code: String,
}

impl FileChange {
    pub fn staged(&self) -> bool {
        let index = self.code.chars().next().unwrap_or(' ');
        index != ' ' && index != '?'
    }

    pub fn untracked(&self) -> bool {
        self.code == "??"
    }

    /// One word for the change: added, modified, deleted, renamed or untracked.
    pub fn describe(&self) -> &'static str {
        let letters: String = self.code.chars().filter(|c| *c != ' ').collect();
        match letters.chars().next() {
            Some('?') => "untracked",
            Some('A') => "added",
            Some('D') => "deleted",
            Some('R') => "renamed",
            _ => "modified",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<FileChange>,
}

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

pub fn status(root: &Path) -> Result<Status> {
    let text = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "--branch",
            "--untracked-files=all",
        ],
    )?;
    Ok(parse_status(&text))
}

pub fn parse_status(text: &str) -> Status {
    let mut status = Status::default();
    for line in text.lines() {
        if let Some(header) = line.strip_prefix("## ") {
            parse_branch(header, &mut status);
        } else if line.len() > 3 {
            let path = line[3..].rsplit(" -> ").next().unwrap_or(&line[3..]);
            status.changes.push(FileChange {
                path: path.trim_matches('"').to_string(),
                code: line[..2].to_string(),
            });
        }
    }
    status
}

/// `main...origin/main [ahead 1, behind 2]` or `No commits yet on main`.
fn parse_branch(header: &str, status: &mut Status) {
    let header = header.trim_start_matches("No commits yet on ");
    let (names, counts) = header.split_once(" [").unwrap_or((header, ""));
    let (branch, upstream) = names
        .split_once("...")
        .map_or((names, None), |(b, u)| (b, Some(u)));
    status.branch = branch.to_string();
    status.upstream = upstream.map(str::to_string);
    for part in counts.trim_end_matches(']').split(", ") {
        if let Some(n) = part.strip_prefix("ahead ") {
            status.ahead = n.parse().unwrap_or(0);
        } else if let Some(n) = part.strip_prefix("behind ") {
            status.behind = n.parse().unwrap_or(0);
        }
    }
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
    let staged = git(root, &["diff", "--cached", "--", &change.path])?;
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

/// Stage everything and commit: for the first commit of a project rlab just created.
pub fn commit_everything(root: &Path, message: &str) -> Result<String> {
    git(root, &["add", "-A"])?;
    commit(root, message)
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
/// delete an untracked one.
pub fn discard(root: &Path, change: &FileChange) -> Result<()> {
    if change.untracked() {
        let path = root.join(&change.path);
        return std::fs::remove_file(&path).map_err(Error::io(&path));
    }
    git(
        root,
        &[
            "restore",
            "--staged",
            "--worktree",
            "--source=HEAD",
            "--",
            &change.path,
        ],
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests;
