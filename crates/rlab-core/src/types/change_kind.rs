//! How one substep reads in a workflow revision: the verdict the planner gave it, or what
//! the change does to it downstream.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChangeKind {
    Unchanged,
    Redo,
    Replaced,
    New,
    Removed,
    /// Kept, but built on a substep that is redone or new: it reruns after that passes.
    OutOfDate,
}

impl ChangeKind {
    /// The substep's earlier results no longer count once the revision is approved.
    pub fn supersedes_results(self) -> bool {
        matches!(
            self,
            ChangeKind::Redo | ChangeKind::Replaced | ChangeKind::Removed | ChangeKind::OutOfDate
        )
    }
}
