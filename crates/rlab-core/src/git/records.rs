//! Committing rlab's own project records that belong to no single substep: the approved
//! workflow, the project settings and generated playbooks, and the move of rlab's files
//! from `research/` to `.rlab/`. Session ids, locks and other state under `.rlab/state/`
//! stay out (they are gitignored).

use std::path::Path;

use super::git;
use crate::error::Result;
use crate::project::layout;

/// Where rlab kept its records before they moved to `.rlab/`. Tracked files still listed
/// there are committed as removed once they are gone.
const LEGACY: [&str; 8] = [
    "research/rlab.toml",
    "research/workflow.json",
    "research/cards",
    "research/traces",
    "research/checks",
    "research/generated",
    "research/playbooks",
    "research/checkers",
];

/// The record paths to commit: those that exist, and legacy ones git still tracks.
fn record_paths(root: &Path) -> Result<Vec<String>> {
    let current = [
        layout::workflow_path(root),
        layout::workflow_history_dir(root),
        layout::config_path(root),
        layout::generated_dir(root),
        layout::playbooks_dir(root),
        layout::checkers_dir(root),
    ];
    let mut paths: Vec<String> = current
        .iter()
        .filter(|path| path.exists())
        .filter_map(|path| relative(root, path))
        .collect();
    let mut tracked = vec!["ls-files", "--"];
    tracked.extend(LEGACY);
    for file in git(root, &tracked)?.lines() {
        if !root.join(file).exists() {
            paths.push(file.to_string());
        }
    }
    Ok(paths)
}

/// Commit rlab's own records if any changed. Returns the new commit's hash, if any.
pub fn commit_records(root: &Path) -> Result<Option<String>> {
    let paths = record_paths(root)?;
    commit_paths(root, &paths, "Update rlab's workflow and project records")
}

/// Stage `paths` (additions, changes and removals) and commit exactly what got staged.
/// Committing the staged files rather than `paths` matters: a path git has no file for,
/// such as an empty folder, would make `git commit` fail. Returns the commit's hash, or
/// `None` when nothing among `paths` changed.
pub(super) fn commit_paths(root: &Path, paths: &[String], message: &str) -> Result<Option<String>> {
    if paths.is_empty() {
        return Ok(None);
    }
    let mut add = vec!["add", "-A", "--"];
    add.extend(paths.iter().map(String::as_str));
    git(root, &add)?;
    // `-z`: without it git quotes names with non-ASCII letters ("caf\303\251.py"), and
    // the quoted name is not a path `git commit` can find.
    let mut staged = vec!["diff", "--cached", "--name-only", "--relative", "-z", "--"];
    staged.extend(paths.iter().map(String::as_str));
    let staged = git(root, &staged)?;
    let files: Vec<&str> = staged.split('\0').filter(|path| !path.is_empty()).collect();
    if files.is_empty() {
        return Ok(None);
    }
    let mut commit = vec!["commit", "-q", "-m", message, "--"];
    commit.extend(files);
    git(root, &commit)?;
    Ok(Some(
        git(root, &["rev-parse", "--short", "HEAD"])?
            .trim()
            .to_string(),
    ))
}

/// Done cards whose card file has changes git has not committed: substeps that passed
/// their check but whose commit never happened.
pub fn uncommitted_cards(root: &Path) -> Result<Vec<String>> {
    let cards = layout::cards_dir(root);
    let Some(cards_relative) = relative(root, &cards) else {
        return Ok(Vec::new());
    };
    let status = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "--untracked-files=all",
            "--",
            &cards_relative,
        ],
    )?;
    Ok(status
        .lines()
        .filter_map(|line| line.get(3..))
        .filter_map(|path| Path::new(path).file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .collect())
}

/// `path` relative to `root`, as git takes it.
pub(super) fn relative(root: &Path, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(root).ok()?;
    Some(inside.to_string_lossy().into_owned())
}
