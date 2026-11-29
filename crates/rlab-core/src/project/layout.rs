//! Canonical on-disk layout for Assay project metadata.
//!
//! All rlab-managed metadata lives under `<root>/.rlab/`, keeping `<root>/research/`
//! clean for the researcher's own papers, experiments, datasets, models, and notes.
//! Ephemeral local runtime state (session ids, locks, interrupted work, tile layout,
//! plan drafts, checker scratch) lives under `<root>/.rlab/state/` and is gitignored.

use std::path::{Path, PathBuf};

/// Hidden project metadata directory at `<root>/.rlab`.
pub const META_DIR: &str = ".rlab";
/// Ephemeral local state directory inside `.rlab/` (gitignored).
pub const STATE_DIR: &str = "state";

pub fn meta_dir(root: &Path) -> PathBuf {
    root.join(META_DIR)
}

pub fn state_dir(root: &Path) -> PathBuf {
    meta_dir(root).join(STATE_DIR)
}

pub fn config_path(root: &Path) -> PathBuf {
    meta_dir(root).join("rlab.toml")
}

pub fn cards_dir(root: &Path) -> PathBuf {
    meta_dir(root).join("cards")
}

pub fn traces_dir(root: &Path) -> PathBuf {
    meta_dir(root).join("traces")
}

pub fn checks_dir(root: &Path) -> PathBuf {
    meta_dir(root).join("checks")
}

pub fn generated_dir(root: &Path) -> PathBuf {
    meta_dir(root).join("generated")
}

pub fn playbooks_dir(root: &Path) -> PathBuf {
    meta_dir(root).join("playbooks")
}

pub fn checkers_dir(root: &Path) -> PathBuf {
    meta_dir(root).join("checkers")
}

pub fn workflow_path(root: &Path) -> PathBuf {
    meta_dir(root).join("workflow.json")
}

/// Earlier revisions of the approved workflow and the changes that replaced them
/// (committed, so the history travels with the project).
pub fn workflow_history_dir(root: &Path) -> PathBuf {
    meta_dir(root).join("workflow-history")
}

/// A task's own experiment folder, `research/experiments/<task>/`: its run scripts,
/// runs and results.
pub fn experiment_dir(root: &Path, task_id: &str) -> PathBuf {
    root.join("research/experiments").join(task_id)
}

pub fn sessions_path(root: &Path) -> PathBuf {
    state_dir(root).join("sessions.json")
}

pub fn working_path(root: &Path) -> PathBuf {
    state_dir(root).join("working.json")
}

pub fn lock_path(root: &Path) -> PathBuf {
    state_dir(root).join("lock")
}

pub fn plans_dir(root: &Path) -> PathBuf {
    state_dir(root).join("plans")
}

pub fn check_work_dir(root: &Path) -> PathBuf {
    state_dir(root).join("check")
}

pub fn graph_layout_path(root: &Path) -> PathBuf {
    state_dir(root).join("graph-layout.json")
}

pub fn kaggle_metadata_dir(root: &Path) -> PathBuf {
    state_dir(root).join("kaggle-metadata")
}

pub fn is_project(root: &Path) -> bool {
    meta_dir(root).is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_and_state_live_under_dot_rlab() {
        let root = Path::new("/proj");
        assert_eq!(meta_dir(root), PathBuf::from("/proj/.rlab"));
        assert_eq!(config_path(root), PathBuf::from("/proj/.rlab/rlab.toml"));
        assert_eq!(cards_dir(root), PathBuf::from("/proj/.rlab/cards"));
        assert_eq!(traces_dir(root), PathBuf::from("/proj/.rlab/traces"));
        assert_eq!(checks_dir(root), PathBuf::from("/proj/.rlab/checks"));
        assert_eq!(
            workflow_path(root),
            PathBuf::from("/proj/.rlab/workflow.json")
        );
        assert_eq!(
            sessions_path(root),
            PathBuf::from("/proj/.rlab/state/sessions.json")
        );
        assert_eq!(
            working_path(root),
            PathBuf::from("/proj/.rlab/state/working.json")
        );
        assert_eq!(lock_path(root), PathBuf::from("/proj/.rlab/state/lock"));
        assert_eq!(
            graph_layout_path(root),
            PathBuf::from("/proj/.rlab/state/graph-layout.json")
        );
    }
}
