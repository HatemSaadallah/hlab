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

/// Commit `task_id`'s files with `message`. Returns the new commit's hash, or `None`
/// when none of its files changed.
pub fn commit_task(project: &Project, task_id: &str, message: &str) -> Result<Option<String>> {
    let root = &project.root;
    let paths = task_paths(project, task_id)?;
    if paths.is_empty() {
        return Ok(None);
    }
    let mut add = vec!["add", "--"];
    add.extend(paths.iter().map(String::as_str));
    git(root, &add)?;
    let mut staged = vec!["diff", "--cached", "--name-only", "--"];
    staged.extend(paths.iter().map(String::as_str));
    if git(root, &staged)?.trim().is_empty() {
        return Ok(None);
    }
    let message = without_ai_coauthors(message);
    let mut commit = vec!["commit", "-q", "-m", message.as_str(), "--"];
    commit.extend(paths.iter().map(String::as_str));
    git(root, &commit)?;
    Ok(Some(
        git(root, &["rev-parse", "--short", "HEAD"])?
            .trim()
            .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::trace::{self, TraceEvent};
    use crate::types::Kind;

    fn project_with_task() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]).unwrap();
        git(root, &["config", "user.email", "test@example.org"]).unwrap();
        git(root, &["config", "user.name", "Test"]).unwrap();
        crate::project::scaffold::init(root, None).unwrap();
        let card =
            crate::project::scaffold::new_card(root, Kind::Feature, "Write notes", None).unwrap();
        (dir, card.meta.id)
    }

    #[test]
    fn a_task_commit_holds_only_that_tasks_files() {
        let (dir, task) = project_with_task();
        let root = dir.path();
        std::fs::write(root.join("notes.md"), "mine").unwrap();
        std::fs::write(root.join("other-agent.py"), "half done").unwrap();
        let project = Project::load(root).unwrap();
        let produced = TraceKind::FileProduced {
            path: root.join("notes.md").to_string_lossy().into_owned(),
            sha256: String::new(),
        };
        trace::append(
            &project.trace_path(&task),
            &TraceEvent::now(&task, "work", produced),
        )
        .unwrap();
        let project = Project::load(root).unwrap();
        let hash = commit_task(&project, &task, "Finish substep: Write notes").unwrap();
        assert!(hash.is_some());
        let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert!(committed.contains("notes.md"));
        assert!(!committed.contains("other-agent.py"));
    }

    #[test]
    fn nothing_changed_means_no_commit() {
        let (dir, task) = project_with_task();
        let project = Project::load(dir.path()).unwrap();
        commit_task(&project, &task, "first").unwrap();
        assert_eq!(commit_task(&project, &task, "again").unwrap(), None);
    }
}
