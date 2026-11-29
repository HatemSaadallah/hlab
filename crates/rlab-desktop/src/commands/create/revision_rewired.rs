//! How a revision changes what a kept or redone substep builds on, in words for the
//! review. A substep that stops waiting for one that is being redone keeps its results,
//! so the researcher has to see that it was rewired, not only that it is "unchanged".

use rlab_core::project::plan::proposal::Proposal;
use rlab_core::project::plan::revision::{DiffEntry, RevisionDiff};
use rlab_core::types::ChangeKind;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Rewiring {
    pub text: String,
    /// It no longer waits for a substep the revision redoes, replaces or removes.
    pub warning: bool,
}

/// What changed in what `entry` builds on, or `None` when nothing did.
pub fn rewiring(
    before: &Proposal,
    after: &Proposal,
    diff: &RevisionDiff,
    entry: &DiffEntry,
) -> Option<Rewiring> {
    if entry.dependencies_dropped.is_empty() && entry.dependencies_added.is_empty() {
        return None;
    }
    let title = |id: &String| {
        after
            .substep(id)
            .or_else(|| before.substep(id))
            .map_or_else(|| id.clone(), |substep| substep.title.clone())
    };
    let changing = |id: &String| {
        diff.entry(id).is_some_and(|other| {
            matches!(
                other.change,
                ChangeKind::Redo | ChangeKind::Replaced | ChangeKind::Removed
            )
        })
    };
    let mut parts = Vec::new();
    if !entry.dependencies_dropped.is_empty() {
        let dropped: Vec<String> = entry
            .dependencies_dropped
            .iter()
            .map(|id| {
                let note = if changing(id) {
                    " (which this change redoes or takes out)"
                } else {
                    ""
                };
                format!("“{}”{note}", title(id))
            })
            .collect();
        parts.push(format!("No longer waits for {}", dropped.join(", ")));
    }
    if !entry.dependencies_added.is_empty() {
        let added: Vec<String> = entry
            .dependencies_added
            .iter()
            .map(|id| format!("“{}”", title(id)))
            .collect();
        parts.push(format!("now builds on {}", added.join(", ")));
    }
    let mut text = parts.join("; ");
    text.push('.');
    Some(Rewiring {
        warning: entry.dependencies_dropped.iter().any(changing),
        text: capitalise(&text),
    })
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
