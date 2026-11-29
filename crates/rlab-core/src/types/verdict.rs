//! What a workflow revision does with a substep the approved workflow already has.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Stays as it is.
    Keep,
    /// Reopened with a change note and checked again.
    Redo,
    /// Superseded by new substeps.
    Replace,
    /// Dropped from the workflow.
    Remove,
}

impl Verdict {
    pub const ALL: [Verdict; 4] = [
        Verdict::Keep,
        Verdict::Redo,
        Verdict::Replace,
        Verdict::Remove,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Verdict::Keep => "keep",
            Verdict::Redo => "redo",
            Verdict::Replace => "replace",
            Verdict::Remove => "remove",
        }
    }

    /// The substep stays in the revised workflow.
    pub fn stays(self) -> bool {
        matches!(self, Verdict::Keep | Verdict::Redo)
    }
}
