//! Committing Assay's own project records that belong to no single substep: the approved
//! workflow and its history, the project settings and generated playbooks, the workflow's
//! and the lead's traces, the decision log, the rule files a revision just approved wrote,
//! substeps that have not started yet, and the move of Assay's files from `research/` to
//! `.rlab/`. Session ids, locks and other state under `.rlab/state/` stay out (they are
//! gitignored), and so does everything of a substep whose agent has started: other
//! agents may be working on it.

use std::path::{Path, PathBuf};

use super::git;
use crate::error::{Error, Result};
use crate::project::plan::{revision, store};
use crate::project::{Project, layout};
use crate::types::Status;

/// Where Assay kept its records before they moved to `.rlab/`. Tracked files still listed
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

/// The record paths to commit: those that exist, and legacy ones git still tracks. The
/// rule files revision `approved` wrote are added only for its own commit: later, an
/// agent at work may be editing one next to its code.
fn record_paths(root: &Path, approved: Option<u32>) -> Result<Vec<String>> {
    let mut current = vec![
        layout::workflow_path(root),
        layout::workflow_history_dir(root),
        layout::config_path(root),
        layout::generated_dir(root),
        layout::playbooks_dir(root),
        layout::checkers_dir(root),
        crate::project::decisions::path(root),
    ];
    current.extend(workflow_traces(root)?);
    current.extend(unstarted_substeps(root)?);
    if let Some(revision) = approved {
        current.extend(approved_rule_files(root, revision)?);
    }
    let mut paths: Vec<String> = current
        .iter()
        .filter(|path| path.exists())
        .filter_map(|path| relative(root, path))
        .collect();
    paths.extend(removed_records(root)?);
    let mut tracked = vec!["ls-files", "--"];
    tracked.extend(LEGACY);
    for file in git(root, &tracked)?.lines() {
        if !root.join(file).exists() {
            paths.push(file.to_string());
        }
    }
    Ok(paths)
}

fn approved_rule_files(root: &Path, revision: u32) -> Result<Vec<PathBuf>> {
    let Some(manifest) = store::load_manifest(root)? else {
        return Ok(Vec::new());
    };
    let files = revision::rule_files(root, &manifest.id, revision)?;
    Ok(files.iter().map(|file| root.join(file)).collect())
}

/// The workflow's own traces (its planning history) and the lead's trace.
fn workflow_traces(root: &Path) -> Result<Vec<PathBuf>> {
    let dir = layout::traces_dir(root);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(&dir)(err)),
    };
    let lead = format!("{}.jsonl", crate::agent::LEAD_ID);
    let mut traces = Vec::new();
    for entry in entries {
        let path = entry.map_err(Error::io(&dir))?.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let workflow = name.starts_with("workflow-") && name.ends_with(".jsonl");
        if workflow || name == lead {
            traces.push(path);
        }
    }
    Ok(traces)
}

/// The card and trace of every workflow substep that is waiting to start, as approval
/// wrote them. A substep keeps the `plan` status while its agent works, so one counts
/// as started as soon as its trace shows any activity, and then stays out.
fn unstarted_substeps(root: &Path) -> Result<Vec<PathBuf>> {
    let Some(manifest) = store::load_manifest(root)? else {
        return Ok(Vec::new());
    };
    let project = Project::load(root)?;
    let mut paths = Vec::new();
    for task in manifest.tasks.values() {
        let waiting = project
            .card(task)
            .is_some_and(|card| card.meta.status == Status::Plan);
        if waiting && !revision::has_started(&project, task) {
            paths.push(layout::cards_dir(root).join(format!("{task}.md")));
            paths.push(project.trace_path(task));
        }
    }
    Ok(paths)
}

/// Cards and traces git tracks that are gone, such as a planner's once its plan was
/// approved: committed as removed. A removed file is nobody's work in progress.
fn removed_records(root: &Path) -> Result<Vec<String>> {
    let folders: Vec<String> = [layout::cards_dir(root), layout::traces_dir(root)]
        .iter()
        .filter_map(|dir| relative(root, dir))
        .collect();
    let mut args = vec!["ls-files", "-z", "--deleted", "--"];
    args.extend(folders.iter().map(String::as_str));
    Ok(git(root, &args)?
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect())
}

/// Commit Assay's own records if any changed. Returns the new commit's hash, if any.
pub fn commit_records(root: &Path) -> Result<Option<String>> {
    let paths = record_paths(root, None)?;
    commit_paths(root, &paths, "Update Assay's workflow and project records")
}

/// Commit Assay's records right after revision `revision` of the workflow was approved,
/// so the change is in the history before any agent works on it.
pub fn commit_approved_revision(root: &Path, revision: u32) -> Result<Option<String>> {
    let paths = record_paths(root, Some(revision))?;
    let message = format!("Approve workflow revision {revision}");
    commit_paths(root, &paths, &message)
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

/// Cards whose card file has changes git has not committed, such as done substeps whose
/// commit never happened.
pub fn uncommitted_cards(root: &Path) -> Result<Vec<String>> {
    changed_stems(root, &layout::cards_dir(root))
}

/// Cards whose trace has changes git has not committed. The workflow's and the lead's
/// traces are listed too; they have no card.
pub fn uncommitted_traces(root: &Path) -> Result<Vec<String>> {
    changed_stems(root, &layout::traces_dir(root))
}

/// The names, without extension, of the files in `dir` that git sees changed.
fn changed_stems(root: &Path, dir: &Path) -> Result<Vec<String>> {
    let Some(dir_relative) = relative(root, dir) else {
        return Ok(Vec::new());
    };
    let status = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "--untracked-files=all",
            "--",
            &dir_relative,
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

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
