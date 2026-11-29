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
        let hash = commit_task(&project, &task, "Finish substep: Write notes")
            .unwrap()
            .hash;
        assert!(hash.is_some());
        let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert!(committed.contains("notes.md"));
        assert!(!committed.contains("other-agent.py"));
    }

    #[test]
    fn a_checkpoint_the_task_wrote_stays_out_of_its_commit() {
        let (dir, task) = project_with_task();
        let root = dir.path();
        std::fs::write(root.join("notes.md"), "mine").unwrap();
        let checkpoint = std::fs::File::create(root.join("model.pt")).unwrap();
        checkpoint.set_len(LARGE_FILE_BYTES + 1).unwrap();
        let project = Project::load(root).unwrap();
        for file in ["notes.md", "model.pt"] {
            let produced = TraceKind::FileProduced {
                path: root.join(file).to_string_lossy().into_owned(),
                sha256: String::new(),
            };
            trace::append(
                &project.trace_path(&task),
                &TraceEvent::now(&task, "work", produced),
            )
            .unwrap();
        }
        let project = Project::load(root).unwrap();
        let commit = commit_task(&project, &task, "Finish substep").unwrap();
        assert!(commit.hash.is_some());
        assert_eq!(commit.too_large, vec!["model.pt".to_string()]);
        let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert!(committed.contains("notes.md"));
        assert!(!committed.contains("model.pt"));
    }

    #[test]
    fn nothing_changed_means_no_commit() {
        let (dir, task) = project_with_task();
        let project = Project::load(dir.path()).unwrap();
        commit_task(&project, &task, "first").unwrap();
        assert_eq!(commit_task(&project, &task, "again").unwrap().hash, None);
    }

    #[test]
    fn files_the_agent_names_are_committed_and_ignored_ones_skipped() {
        let (dir, task) = project_with_task();
        let root = dir.path();
        std::fs::write(root.join(".gitignore"), "data/\n").unwrap();
        std::fs::write(root.join("uv.lock"), "lock").unwrap();
        std::fs::create_dir_all(root.join("figures")).unwrap();
        std::fs::write(root.join("figures/fig1.png"), "png").unwrap();
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::write(root.join("data/raw.bin"), "big").unwrap();
        let files = ["uv.lock", "figures/", "data/raw.bin"].map(String::from);
        let problems = crate::workflow::record_changed_files(root, &task, "work", &files).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        let project = Project::load(root).unwrap();
        assert!(
            commit_task(&project, &task, "Finish substep")
                .unwrap()
                .hash
                .is_some()
        );
        let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert!(committed.contains("uv.lock"));
        assert!(committed.contains("figures/fig1.png"));
        assert!(!committed.contains("data/raw.bin"));
    }

    #[test]
    fn an_agent_cannot_claim_rlab_records_or_files_outside_the_project() {
        let (dir, task) = project_with_task();
        let files = [".rlab/rlab.toml", "../elsewhere.txt", "missing.txt"].map(String::from);
        let problems =
            crate::workflow::record_changed_files(dir.path(), &task, "work", &files).unwrap();
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn rlab_records_are_committed_including_the_move_out_of_research() {
        let (dir, _) = project_with_task();
        let root = dir.path();
        std::fs::create_dir_all(root.join("research")).unwrap();
        std::fs::write(root.join("research/rlab.toml"), "old").unwrap();
        git(root, &["add", "research/rlab.toml"]).unwrap();
        git(root, &["commit", "-q", "-m", "old layout"]).unwrap();
        std::fs::remove_file(root.join("research/rlab.toml")).unwrap();
        assert!(super::super::commit_records(root).unwrap().is_some());
        let committed = git(root, &["show", "--name-status", "--format=", "HEAD"]).unwrap();
        assert!(committed.contains("D\tresearch/rlab.toml"), "{committed}");
        assert!(committed.contains(".rlab/rlab.toml"), "{committed}");
        assert_eq!(super::super::commit_records(root).unwrap(), None);
    }

    #[test]
    fn earlier_revisions_of_the_workflow_are_committed_with_rlab_records() {
        let (dir, _) = project_with_task();
        let root = dir.path();
        let history = crate::project::layout::workflow_history_dir(root);
        std::fs::create_dir_all(&history).unwrap();
        std::fs::write(history.join("workflow-f0001-r1.json"), "{}").unwrap();
        assert!(super::super::commit_records(root).unwrap().is_some());
        let committed = git(root, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert!(
            committed.contains(".rlab/workflow-history/workflow-f0001-r1.json"),
            "{committed}"
        );
    }

    #[test]
    fn a_card_with_uncommitted_changes_is_listed() {
        let (dir, task) = project_with_task();
        let root = dir.path();
        assert_eq!(
            super::super::uncommitted_cards(root).unwrap(),
            vec![task.clone()]
        );
        let project = Project::load(root).unwrap();
        commit_task(&project, &task, "Finish substep").unwrap();
        assert!(super::super::uncommitted_cards(root).unwrap().is_empty());
    }
}
