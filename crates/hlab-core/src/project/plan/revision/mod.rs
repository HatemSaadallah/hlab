//! Changing the approved workflow. Only one workflow is active at a time, and an
//! approved workflow is never edited in place: the researcher asks for a change, a
//! revision planner drafts it against where every substep stands (`start`, `draft`),
//! the researcher reviews it as a diff (`diff`), and approving it carries the diff out
//! as one transaction and gives the manifest its next revision number (`apply`).

mod apply;
mod diff;
mod draft;
mod history;
mod start;

pub use apply::{AppliedRevision, approve_revision};
pub use diff::{DiffEntry, RevisionDiff, diff, has_started};
pub use draft::{
    RevisionDraft, RevisionProposal, RuleChange, SubstepVerdict, draft_path, load_draft,
    new_substeps, remove_draft, validate,
};
pub use history::rule_files;
pub use start::{context, propose_revision, start_revision};

use crate::project::card::Card;

/// Whether `card` is a planner drafting a change to the approved workflow: a planner
/// whose parent is the workflow it changes.
pub fn is_revision_planner(card: &Card) -> bool {
    super::is_planner(card) && card.meta.parent.is_some()
}

#[cfg(test)]
mod impact_tests;
#[cfg(test)]
mod tests;
