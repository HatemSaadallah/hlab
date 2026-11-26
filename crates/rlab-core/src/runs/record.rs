//! A run on disk: `research/experiments/<card>/runs/<run>/` holds `run.json`, `log.txt`,
//! `metrics.jsonl` and, once the run ends, `exit_code`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunKind {
    /// A few steps to prove the pipeline works.
    Smoke,
    /// The pre-registered run.
    Full,
}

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Running,
    Finished(i32),
}

pub fn runs_dir(root: &Path, card_id: &str) -> PathBuf {
    root.join("research/experiments").join(card_id).join("runs")
}

pub fn run_dir(root: &Path, card_id: &str, run: &str) -> PathBuf {
    runs_dir(root, card_id).join(run)
}

impl RunRecord {
    pub fn dir(&self, root: &Path) -> PathBuf {
        run_dir(root, &self.card, &self.run)
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        let dir = self.dir(root);
        std::fs::create_dir_all(&dir).map_err(|source| Error::Io {
            path: dir.clone(),
            source,
        })?;
        let path = dir.join("run.json");
        let text = serde_json::to_string_pretty(self)
            .map_err(|source| Error::Trace { line: 0, source })?;
        std::fs::write(&path, text).map_err(|source| Error::Io { path, source })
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

/// The newest run of `kind` that finished with exit code 0, if any.
pub fn latest_success(root: &Path, card_id: &str, kind: RunKind) -> Result<Option<RunRecord>> {
    Ok(list(root, card_id)?
        .into_iter()
        .rev()
        .find(|record| record.kind == kind && record.local_state(root) == RunState::Finished(0)))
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
