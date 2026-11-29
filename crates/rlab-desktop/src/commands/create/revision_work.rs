//! The running work a proposed change makes obsolete, and what it does to the time
//! left, in the review's words.

use std::time::{SystemTime, UNIX_EPOCH};

use rlab_app::eta::revision_estimate;
use rlab_core::project::plan::Proposal;
use rlab_core::project::plan::revision::{DiffEntry, RevisionDiff};
use rlab_core::runs::record;
use rlab_core::types::RunState;
use serde::Serialize;

use super::revision_review::{Snapshot, change_label, minutes_words};

/// A running agent whose work the change would redo, replace, remove or make out of date.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ObsoleteAgent {
    pub card_id: String,
    pub title: String,
    /// What the change does to its substep: "Replaced", "Out of date", …
    pub change_label: String,
}

/// A run still going for such a substep.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ObsoleteRun {
    pub card_id: String,
    pub run: String,
    pub title: String,
    pub target: String,
    pub started: f64,
    pub change_label: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EstimateChange {
    /// "about 3 h 20 min" left now; none when nothing is left.
    pub now: Option<String>,
    /// Left after the change.
    pub after: Option<String>,
    /// "Adds about 1 h 30 min", "Saves about 20 min", "About the same".
    pub delta: String,
    /// Substeps with no estimate at all, left out of both.
    pub unknown: u32,
    /// What earlier runs of the work that reruns used on the cluster.
    pub cluster: Option<String>,
}

fn superseded(diff: &RevisionDiff) -> impl Iterator<Item = (&DiffEntry, &str)> {
    diff.entries
        .iter()
        .filter(|entry| entry.change.supersedes_results())
        .filter_map(|entry| Some((entry, entry.task.as_deref()?)))
}

pub fn obsolete_agents(snapshot: &Snapshot, diff: &RevisionDiff) -> Vec<ObsoleteAgent> {
    superseded(diff)
        .filter(|(_, task)| snapshot.running.contains(*task))
        .map(|(entry, task)| ObsoleteAgent {
            card_id: task.to_string(),
            title: entry.title.clone(),
            change_label: change_label(entry.change).to_string(),
        })
        .collect()
}

pub fn obsolete_runs(snapshot: &Snapshot, diff: &RevisionDiff) -> Vec<ObsoleteRun> {
    let mut runs = Vec::new();
    for (entry, task) in superseded(diff) {
        for run in record::list(&snapshot.root, task).unwrap_or_default() {
            if run.local_state(&snapshot.root) != RunState::Running {
                continue;
            }
            runs.push(ObsoleteRun {
                card_id: task.to_string(),
                title: entry.title.clone(),
                target: run.target.clone(),
                started: run.started_ms as f64 / 1000.0,
                change_label: change_label(entry.change).to_string(),
                run: run.run,
            });
        }
    }
    runs
}

/// The time left before and after the change, from the workflow's ETA code. `None`
/// when neither has anything to estimate.
pub fn estimate(
    snapshot: &Snapshot,
    after: &Proposal,
    diff: &RevisionDiff,
) -> Option<EstimateChange> {
    let slots = rlab_core::project::settings::load(&snapshot.root)
        .map(|settings| settings.max_sessions)
        .ok()?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    let estimate = revision_estimate(
        &snapshot.manifest,
        after,
        diff,
        &snapshot.project,
        &snapshot.statuses,
        slots,
        now_ms,
    )
    .ok()?;
    if estimate.minutes_now.is_none() && estimate.minutes_after.is_none() {
        return None;
    }
    let delta = estimate.minutes_after.unwrap_or(0.0) - estimate.minutes_now.unwrap_or(0.0);
    let cluster = (estimate.cluster_runs > 0).then(|| {
        let runs = if estimate.cluster_runs == 1 {
            "1 earlier run".to_string()
        } else {
            format!("{} earlier runs", estimate.cluster_runs)
        };
        format!(
            "Rerunning costs about {:.1} slice-hours on the cluster, judging by {runs} of the work that reruns",
            estimate.cluster_hours
        )
    });
    Some(EstimateChange {
        now: estimate
            .minutes_now
            .map(|minutes| format!("about {}", minutes_words(minutes))),
        after: estimate
            .minutes_after
            .map(|minutes| format!("about {}", minutes_words(minutes))),
        delta: delta_words(delta),
        unknown: estimate.unknown_after as u32,
        cluster,
    })
}

/// Within five minutes either way reads as the same.
fn delta_words(minutes: f64) -> String {
    if minutes.abs() < 5.0 {
        return "About the same time left".to_string();
    }
    let amount = minutes_words(minutes.abs());
    if minutes > 0.0 {
        format!("Adds about {amount}")
    } else {
        format!("Saves about {amount}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_changes_in_time_read_as_the_same() {
        assert_eq!(delta_words(3.0), "About the same time left");
        assert_eq!(delta_words(90.0), "Adds about 1 h 30 min");
        assert_eq!(delta_words(-20.0), "Saves about 20 min");
    }
}
