//! Committing one task on its own: only the files it produced, its own experiment folder
//! and its Assay records, so work other agents still have in progress never ends up in
//! the commit.

use std::path::{Path, PathBuf};

use super::records::relative;
use super::{git, without_ai_coauthors};
use crate::error::Result;
use crate::project::trace::TraceKind;
use crate::project::{Project, layout};

/// The project-relative paths that belong to `task_id`'s commit once it passed its check.
/// Excludes `.rlab/` internal metadata and raw `research/experiments/*/runs/` logs/metrics.
pub fn task_paths(project: &Project, task_id: &str) -> Result<Vec<String>> {
    let mut paths = own_records(project);
    for event in project.trace(task_id)? {
        if let TraceKind::FileProduced { path, .. } = event.kind {
            paths.push(PathBuf::from(path));
        }
    }
    paths.extend(declared_outputs(project, task_id)?);
    with_experiment_files(project, task_id, paths)
}

/// The deduplicated project-relative paths across all `task_ids` in a completed major step.
pub fn tasks_paths(project: &Project, task_ids: &[String]) -> Result<Vec<String>> {
    let mut all = Vec::new();
    for task_id in task_ids {
        all.extend(task_paths(project, task_id)?);
    }
    all.sort();
    all.dedup();
    Ok(all)
}

/// The paths of a task taken out of the workflow: its own experiment folder (excluding raw
/// runs) and the decision log. Files it produced elsewhere stay out, because the substep
/// that replaced it may be working on them now.
pub fn dropped_task_paths(project: &Project, task_id: &str) -> Result<Vec<String>> {
    let paths = own_records(project);
    with_experiment_files(project, task_id, paths)
}

/// The human-readable decision log that records why changes were made; internal `.rlab/`
/// metadata stays out of git.
fn own_records(project: &Project) -> Vec<PathBuf> {
    vec![crate::project::decisions::path(&project.root)]
}

/// Whether `path` is internal Assay metadata (`.rlab/`) or a raw experiment run folder
/// (`research/experiments/*/runs/`), which stay out of automatic commits even if an older
/// repository has not gitignored them yet.
fn excluded_from_auto_commit(path: &str) -> bool {
    path == ".rlab"
        || path.starts_with(".rlab/")
        || (path.starts_with("research/experiments/")
            && (path.contains("/runs/") || path.ends_with("/runs")))
}

/// `paths` that exist inside the project, relative to it, plus non-run files in the task's
/// experiment folder; sorted, without repeats.
fn with_experiment_files(
    project: &Project,
    task_id: &str,
    paths: Vec<PathBuf>,
) -> Result<Vec<String>> {
    let root = &project.root;
    let mut relative: Vec<String> = paths
        .into_iter()
        .map(|path| {
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        })
        // Files outside the project (e.g. downloads in /tmp) are not part of it.
        .filter_map(|path| path.strip_prefix(root).ok().map(Path::to_path_buf))
        .filter(|path| root.join(path).exists())
        .map(|path| path.to_string_lossy().into_owned())
        .filter(|path| !excluded_from_auto_commit(path))
        .collect();
    relative.extend(
        experiment_files(root, task_id)?
            .into_iter()
            .filter(|path| !excluded_from_auto_commit(path)),
    );
    relative.sort();
    relative.dedup();
    Ok(relative)
}

/// Every file git does not ignore in the task's own experiment folder, tracked files
/// since deleted included. Runs write there themselves (exit codes, environments,
/// audits), and no agent tool reports those files as produced.
fn experiment_files(root: &Path, task_id: &str) -> Result<Vec<String>> {
    let Some(folder) = relative(root, &layout::experiment_dir(root, task_id)) else {
        return Ok(Vec::new());
    };
    let listed = git(
        root,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            &folder,
        ],
    )?;
    Ok(listed
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect())
}

/// Drop gitignored paths: `git add` refuses them and would fail the whole commit, and
/// they are ignored on purpose (data, checkpoints, virtual environments).
fn without_ignored(root: &Path, paths: Vec<String>) -> Result<Vec<String>> {
    if paths.is_empty() {
        return Ok(paths);
    }
    let mut status = vec![
        "status",
        "--porcelain=v1",
        "--ignored",
        "--untracked-files=all",
        "--",
    ];
    status.extend(paths.iter().map(String::as_str));
    let ignored: Vec<String> = git(root, &status)?
        .lines()
        .filter_map(|line| line.strip_prefix("!! "))
        .map(|path| path.trim_end_matches('/').to_string())
        .collect();
    Ok(paths
        .into_iter()
        .filter(|path| {
            !ignored
                .iter()
                .any(|skip| path == skip || path.starts_with(&format!("{skip}/")))
        })
        .collect())
}

/// Every file in the outputs the plan declared for the task (a folder stands for the
/// files inside it), so work made by commands, such as generated figures, is included.
fn declared_outputs(project: &Project, task_id: &str) -> Result<Vec<PathBuf>> {
    let Some(card) = project.card(task_id) else {
        return Ok(Vec::new());
    };
    let playbook = project.playbook(card)?;
    let mut files = Vec::new();
    for template in playbook.steps.iter().flat_map(|step| &step.produces) {
        let relative = template.replace("{id}", task_id);
        if project.root.join(&relative).exists() {
            let hashes = crate::util::hash::output_hashes(&project.root, &relative)?;
            files.extend(hashes.into_iter().map(|(path, _)| PathBuf::from(path)));
        }
    }
    Ok(files)
}

/// Files larger than this stay out of automatic commits: run artifacts would bloat the
/// history and can exceed what a remote accepts.
pub const LARGE_FILE_BYTES: u64 = 20 * 1024 * 1024;

/// Extensions of model weights and checkpoints, which stay out of automatic commits
/// whatever their size: a small one today is a large one after the next run.
pub const WEIGHT_EXTENSIONS: [&str; 4] = ["pt", "pth", "ckpt", "safetensors"];

/// Whether automatic commits leave the file at `path` out: model weights, and anything
/// over [`LARGE_FILE_BYTES`]. A deleted file is never left out, so its removal is
/// committed.
pub fn left_out_of_commits(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let weights = path.extension().is_some_and(|extension| {
        WEIGHT_EXTENSIONS
            .iter()
            .any(|weight| extension.eq_ignore_ascii_case(weight))
    });
    meta.is_file() && (weights || meta.len() > LARGE_FILE_BYTES)
}

/// What committing a task did.
#[derive(Debug, Default, PartialEq)]
pub struct TaskCommit {
    /// The new commit, or `None` when none of the task's files changed.
    pub hash: Option<String>,
    /// Files left out because [`left_out_of_commits`] holds for them.
    pub left_out: Vec<String>,
}

/// Commit `task_id`'s files with `message`, leaving out model weights and large files.
pub fn commit_task(project: &Project, task_id: &str, message: &str) -> Result<TaskCommit> {
    commit_files(&project.root, task_paths(project, task_id)?, message)
}

/// Commit the combined files of `task_ids` (e.g. a completed major step) as one commit,
/// leaving out `.rlab/` metadata, raw runs, model weights, and large files.
pub fn commit_tasks(project: &Project, task_ids: &[String], message: &str) -> Result<TaskCommit> {
    commit_files(&project.root, tasks_paths(project, task_ids)?, message)
}

/// Whether any of `paths` (after filtering out gitignored, model-weight, and oversized
/// files) currently have uncommitted git changes.
pub fn has_uncommitted_paths(root: &Path, paths: &[String]) -> Result<bool> {
    let paths: Vec<String> = without_ignored(root, paths.to_vec())?
        .into_iter()
        .filter(|path| !left_out_of_commits(&root.join(path)))
        .collect();
    if paths.is_empty() {
        return Ok(false);
    }
    let mut args = vec!["status", "--porcelain=v1", "--untracked-files=all", "--"];
    args.extend(paths.iter().map(String::as_str));
    Ok(!git(root, &args)?.trim().is_empty())
}

/// Commit the records and experiment folder of `task_id`, taken out of the workflow.
pub fn commit_dropped_task(project: &Project, task_id: &str, message: &str) -> Result<TaskCommit> {
    commit_files(
        &project.root,
        dropped_task_paths(project, task_id)?,
        message,
    )
}

fn commit_files(root: &Path, paths: Vec<String>, message: &str) -> Result<TaskCommit> {
    let paths = without_ignored(root, paths)?;
    let (left_out, paths): (Vec<String>, Vec<String>) = paths
        .into_iter()
        .partition(|path| left_out_of_commits(&root.join(path)));
    let message = without_ai_coauthors(message);
    let hash = super::records::commit_paths(root, &paths, &message)?;
    Ok(TaskCommit { hash, left_out })
}

#[cfg(test)]
#[path = "task_tests.rs"]
mod tests;
