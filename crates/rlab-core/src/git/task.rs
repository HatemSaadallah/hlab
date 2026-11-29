//! Committing one finished task on its own: only the files it produced and its rlab
//! records, so work other agents still have in progress never ends up in the commit.

use std::path::{Path, PathBuf};

use super::{git, without_ai_coauthors};
use crate::error::Result;
use crate::project::Project;
use crate::project::trace::TraceKind;

/// The project-relative paths that belong to `task_id`'s commit.
pub fn task_paths(project: &Project, task_id: &str) -> Result<Vec<String>> {
    let root = &project.root;
    let mut paths: Vec<PathBuf> = vec![
        project
            .research_dir()
            .join("cards")
            .join(format!("{task_id}.md")),
        project.trace_path(task_id),
        crate::checker::checks_dir(root, task_id),
        crate::project::decisions::path(root),
    ];
    for event in project.trace(task_id)? {
        if let TraceKind::FileProduced { path, .. } = event.kind {
            paths.push(PathBuf::from(path));
        }
    }
    paths.extend(declared_outputs(project, task_id)?);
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
        .collect();
    relative.sort();
    relative.dedup();
    Ok(relative)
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

/// Files larger than this stay out of automatic commits: model checkpoints and other
/// run artifacts would bloat the history and can exceed what a remote accepts.
pub const LARGE_FILE_BYTES: u64 = 20 * 1024 * 1024;

/// What committing a task did.
#[derive(Debug, Default, PartialEq)]
pub struct TaskCommit {
    /// The new commit, or `None` when none of the task's files changed.
    pub hash: Option<String>,
    /// Files left out for being larger than [`LARGE_FILE_BYTES`].
    pub too_large: Vec<String>,
}

/// Commit `task_id`'s files with `message`, leaving out files over [`LARGE_FILE_BYTES`].
pub fn commit_task(project: &Project, task_id: &str, message: &str) -> Result<TaskCommit> {
    let root = &project.root;
    let paths = without_ignored(root, task_paths(project, task_id)?)?;
    let (too_large, paths): (Vec<String>, Vec<String>) = paths
        .into_iter()
        .partition(|path| is_large(&root.join(path)));
    let message = without_ai_coauthors(message);
    let hash = super::records::commit_paths(root, &paths, &message)?;
    Ok(TaskCommit { hash, too_large })
}

fn is_large(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > LARGE_FILE_BYTES)
}

#[cfg(test)]
#[path = "task_tests.rs"]
mod tests;
