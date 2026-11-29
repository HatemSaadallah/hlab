//! `git status` for the project folder: the branch, how it stands against its remote, and
//! every changed file, with paths relative to the project folder even when the project
//! sits inside a larger repository.

use std::path::Path;

use super::git;
use crate::error::Result;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileChange {
    /// Relative to the project folder.
    pub path: String,
    /// Two-letter porcelain code: index state then work-tree state, e.g. "M ", " M", "??".
    pub code: String,
    /// For a rename or copy, the path it came from.
    pub original: Option<String>,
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

    /// Staged as a new file: the last commit does not have it, so restoring the commit
    /// removes it.
    pub fn new_in_index(&self) -> bool {
        self.code.starts_with('A')
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Hash)]
pub struct Status {
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<FileChange>,
}

/// Where the project folder sits inside its repository: `""` at the top, else
/// `"sub/dir/"`.
pub fn prefix(root: &Path) -> Result<String> {
    Ok(git(root, &["rev-parse", "--show-prefix"])?
        .trim()
        .to_string())
}

/// Files staged in an enclosing repository outside the project folder (paths from the
/// repository's top). Empty when the project is the repository itself.
pub fn staged_outside(root: &Path) -> Result<Vec<String>> {
    let prefix = prefix(root)?;
    if prefix.is_empty() {
        return Ok(Vec::new());
    }
    let staged = git(root, &["diff", "--cached", "--name-only", "-z"])?;
    Ok(staged
        .split('\0')
        .filter(|path| !path.is_empty() && !path.starts_with(&prefix))
        .map(str::to_string)
        .collect())
}

/// The repository's top folder, which is the project folder unless the project sits
/// inside a larger repository.
pub fn top_level(root: &Path) -> Result<String> {
    Ok(git(root, &["rev-parse", "--show-toplevel"])?
        .trim()
        .to_string())
}

/// The status of the project folder only: changes elsewhere in an enclosing repository
/// are left out.
pub fn status(root: &Path) -> Result<Status> {
    let text = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--",
            ".",
        ],
    )?;
    let mut status = parse_status(&text);
    let prefix = prefix(root)?;
    if !prefix.is_empty() {
        for change in &mut status.changes {
            change.path = within(&prefix, &change.path);
            change.original = change.original.as_deref().map(|path| within(&prefix, path));
        }
    }
    Ok(status)
}

/// A repository path as seen from the project folder.
fn within(prefix: &str, path: &str) -> String {
    path.strip_prefix(prefix).unwrap_or(path).to_string()
}

/// Parse `git status --porcelain=v1 -z --branch`. Entries are NUL-separated and never
/// quoted, so any file name comes through as it is; a rename is followed by the path it
/// came from.
pub fn parse_status(text: &str) -> Status {
    let mut status = Status::default();
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        if let Some(header) = entry.strip_prefix("## ") {
            parse_branch(header, &mut status);
            continue;
        }
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let moved = code.contains('R') || code.contains('C');
        let original = if moved {
            entries.next().map(str::to_string)
        } else {
            None
        };
        status.changes.push(FileChange {
            path: path.to_string(),
            code: code.to_string(),
            original,
        });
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
