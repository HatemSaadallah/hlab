//! A run on disk: `research/experiments/<card>/runs/<run>/` holds `run.json`, `log.txt`,
//! `metrics.jsonl` and, once the run ends, `exit_code`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::types::{RunKind, RunState};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub run: String,
    pub card: String,
    pub kind: RunKind,
    pub target: String,
    pub started_ms: u64,
    /// Slurm job id, for Slurm targets.
    #[serde(default)]
    pub job_id: Option<String>,
    /// The run's folder on the remote machine, for SSH and Slurm targets.
    #[serde(default)]
    pub remote_dir: Option<String>,
    #[serde(default)]
    pub environment: serde_json::Value,
    /// sha256 over the card's config.yaml and run.sh when the run started: runs with
    /// the same hash are repeats of the same experiment.
    #[serde(default)]
    pub config_hash: Option<String>,
    /// The workflow revision the run was started under. Runs recorded before revisions
    /// existed were all started under revision 1.
    #[serde(default = "crate::project::plan::store::first_revision")]
    pub workflow_revision: u32,
}

pub fn runs_dir(root: &Path, card_id: &str) -> PathBuf {
    root.join("research/experiments").join(card_id).join("runs")
}

/// The cards that have a runs folder, found from the folders alone (no card is parsed).
pub fn cards_with_runs(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join("research/experiments")) else {
        return Vec::new();
    };
    let mut cards: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().join("runs").is_dir())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .collect();
    cards.sort();
    cards
}

pub fn run_dir(root: &Path, card_id: &str, run: &str) -> PathBuf {
    runs_dir(root, card_id).join(run)
}

/// The file in a run folder holding its Slurm job's queue state, as `squeue` last said.
pub const QUEUE_STATE: &str = "queue_state";
/// The queue state of a run the cluster would not take yet (its per-user job limit was
/// reached): Assay submits it when there is room.
pub const WAITING_TO_SUBMIT: &str = "WAITING_TO_SUBMIT";

/// The exit code Assay records for a run that never reached its machine, or whose folder
/// there is gone before it said how it ended.
pub const NOT_LAUNCHED: i32 = 255;

/// How long a remote run may go without a remote folder before Assay takes it that the
/// launch never got through. Launching syncs the project first, which can take a while.
const LAUNCH_GRACE_MS: u64 = 60 * 60 * 1000;

impl RunRecord {
    pub fn dir(&self, root: &Path) -> PathBuf {
        run_dir(root, &self.card, &self.run)
    }

    /// A remote run that has no remote folder long after it started: its launch failed
    /// before Assay learned to record that, so nothing will ever finish it.
    pub fn never_launched(&self, now_ms: u64) -> bool {
        self.target != super::targets::LOCAL
            && self.remote_dir.is_none()
            && now_ms.saturating_sub(self.started_ms) > LAUNCH_GRACE_MS
    }

    /// Record that the run never started on its machine: the reason in its log and
    /// [`NOT_LAUNCHED`] as its exit code, so nothing waits for it.
    pub fn record_not_launched(&self, root: &Path, reason: &str) -> Result<RunState> {
        let line = format!(
            "Assay could not start this run on {}: {reason}",
            self.target
        );
        self.record_ended(root, &line, NOT_LAUNCHED)
    }

    /// Record that the run ended with `code` although it never wrote its own exit code
    /// (it never started, or its folder on the machine is gone): `line` goes in its log.
    pub fn record_ended(&self, root: &Path, line: &str, code: i32) -> Result<RunState> {
        let dir = self.dir(root);
        std::fs::create_dir_all(&dir).map_err(Error::io(&dir))?;
        let log = dir.join("log.txt");
        let mut text = std::fs::read_to_string(&log).unwrap_or_default();
        text.push_str(line);
        text.push('\n');
        crate::util::fs::write_atomic(&log, text)?;
        crate::util::fs::write_atomic(&dir.join("exit_code"), format!("{code}\n"))?;
        Ok(RunState::Finished(code))
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        let dir = self.dir(root);
        std::fs::create_dir_all(&dir).map_err(Error::io(&dir))?;
        let path = dir.join("run.json");
        let text = serde_json::to_string_pretty(self)
            .map_err(|source| Error::Trace { line: 0, source })?;
        crate::util::fs::write_atomic(&path, text)
    }

    /// Remember the job's queue state (`PENDING`, `RUNNING`); empty clears it.
    pub fn save_queue_state(&self, root: &Path, state: &str) -> Result<()> {
        let path = self.dir(root).join(QUEUE_STATE);
        if state.is_empty() {
            return match std::fs::remove_file(&path) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                    Err(Error::Io { path, source: err })
                }
                _ => Ok(()),
            };
        }
        crate::util::fs::write_atomic(&path, format!("{state}\n"))
    }

    fn queue_state(&self, root: &Path) -> Option<String> {
        std::fs::read_to_string(self.dir(root).join(QUEUE_STATE))
            .ok()
            .map(|state| state.trim().to_string())
    }

    /// Whether it waits for the cluster: its job pending in the queue, or not submitted
    /// yet because the per-user job limit was reached.
    pub fn waiting_in_queue(&self, root: &Path) -> bool {
        self.queue_state(root)
            .is_some_and(|state| state == "PENDING" || state == WAITING_TO_SUBMIT)
    }

    /// Whether Assay still has to submit it (the cluster's job limit was reached).
    pub fn waiting_to_submit(&self, root: &Path) -> bool {
        self.job_id.is_none() && self.queue_state(root).as_deref() == Some(WAITING_TO_SUBMIT)
    }

    /// The state as far as the local copy of the run folder knows.
    pub fn local_state(&self, root: &Path) -> RunState {
        let path = self.dir(root).join("exit_code");
        match std::fs::read_to_string(path)
            .ok()
            .and_then(|text| text.trim().parse().ok())
        {
            Some(code) => RunState::Finished(code),
            None => RunState::Running,
        }
    }
}

/// Every run of a card, oldest first.
pub fn list(root: &Path, card_id: &str) -> Result<Vec<RunRecord>> {
    let dir = runs_dir(root, card_id);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(Error::Io { path: dir, source }),
    };
    let mut records = Vec::new();
    for entry in entries.filter_map(std::result::Result::ok) {
        let path = entry.path().join("run.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let record: RunRecord =
            serde_json::from_str(&text).map_err(|source| Error::Trace { line: 0, source })?;
        records.push(record);
    }
    records.sort_by_key(|record| record.started_ms);
    Ok(records)
}

/// The next run id for a card: r1, r2, ...
pub fn next_id(root: &Path, card_id: &str) -> Result<String> {
    let highest = list(root, card_id)?
        .iter()
        .filter_map(|record| record.run.strip_prefix('r')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    Ok(format!("r{}", highest + 1))
}

/// The newest run of `kind` that finished with exit code 0, if any. Runs started under a
/// workflow revision before `counts_from` came before the card was redone and are passed
/// over.
pub fn latest_success(
    root: &Path,
    card_id: &str,
    kind: RunKind,
    counts_from: u32,
) -> Result<Option<RunRecord>> {
    Ok(list(root, card_id)?.into_iter().rev().find(|record| {
        record.kind == kind
            && record.workflow_revision >= counts_from
            && record.local_state(root) == RunState::Finished(0)
    }))
}

/// Hours a run has used: until its exit code was written, or until now if running.
pub fn hours_used(root: &Path, run: &RunRecord) -> f64 {
    let exit = run.dir(root).join("exit_code");
    let end_ms = std::fs::metadata(&exit)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or_else(now_ms, |elapsed| elapsed.as_millis() as u64);
    (end_ms.saturating_sub(run.started_ms) as f64 / 3_600_000.0).max(0.0)
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_recorded_before_revisions_was_started_under_revision_one() {
        let json =
            r#"{"run":"r3","card":"e0004-train","kind":"full","target":"hpc","started_ms":1}"#;
        let record: RunRecord = serde_json::from_str(json).unwrap();
        assert_eq!(record.workflow_revision, 1);
    }

    #[test]
    fn a_successful_run_from_before_the_card_changed_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let json = r#"{"run":"r1","card":"e1","kind":"full","target":"local","started_ms":1}"#;
        let run: RunRecord = serde_json::from_str(json).unwrap();
        run.save(dir.path()).unwrap();
        std::fs::write(run.dir(dir.path()).join("exit_code"), "0").unwrap();
        let counted = |from| latest_success(dir.path(), "e1", RunKind::Full, from).unwrap();
        assert_eq!(counted(1).map(|run| run.run), Some("r1".to_string()));
        assert_eq!(counted(2), None);
    }
}
