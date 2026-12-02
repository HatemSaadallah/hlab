//! The Runs tab: each run of a card as a card of its own, with its measurements.
//! Everything here reads files, so it runs on a blocking task, never the engine thread.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use hlab_core::project::plan::WorkflowManifest;
use hlab_core::runs::metrics::{self, Row};
use hlab_core::runs::record::{self, RunRecord};
use hlab_core::runs::targets::{self, Target};
use hlab_core::types::{ChangeKind, RunKind, RunState, Verdict};
use serde::Serialize;

use super::metrics::{MetricChart, MetricGroup, chartable, charts, groups, last_epoch};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum RunStatus {
    Running,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RunCard {
    pub run: String,
    /// "Full run", "Smoke run".
    pub kind: String,
    pub target: String,
    /// The researcher's own name for the connection ("Sam's HPC").
    pub target_label: Option<String>,
    /// "Slurm cluster", "This computer", …
    pub target_kind: Option<String>,
    pub status: RunStatus,
    /// "Running", "Succeeded", "Failed (exit 2)".
    pub status_label: String,
    pub started: f64,
    pub ended: Option<f64>,
    pub job_id: Option<String>,
    /// "5a56541 with uncommitted changes".
    pub code_version: Option<String>,
    pub gpu: Option<String>,
    pub epoch: Option<f64>,
    /// Relative to the project.
    pub folder: String,
    pub metrics: Vec<MetricGroup>,
    /// Rows in metrics.jsonl.
    pub metric_rows: u32,
    /// Whether anything was logged more than once, so there is something to plot.
    pub chartable: bool,
    pub metrics_error: Option<String>,
    /// The workflow revision the run was started under.
    pub workflow_revision: u32,
    /// Why its results no longer count, when the substep was redone, made out of date or
    /// taken out in a later revision.
    pub superseded: Option<String>,
    /// Files that changed after the run ended (its fingerprint no longer matches), so
    /// it backs no claim until the researcher accepts them.
    pub changed_files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RunsView {
    /// `None` when no card is selected.
    pub card_id: Option<String>,
    pub card_title: String,
    /// Newest first.
    pub runs: Vec<RunCard>,
    /// The connections file could not be read, so runs show the bare target names.
    pub targets_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RunCharts {
    pub run: String,
    pub charts: Vec<MetricChart>,
}

/// Parsed metrics files, kept while the file is unchanged: the tab refreshes every second
/// while agents work, and a long run's file can be large.
/// A file that could not be read is kept too, so its message stays put between refreshes.
type Stamp = (SystemTime, u64);
type Parsed = Result<Arc<Vec<Row>>, String>;
type ParsedFiles = HashMap<PathBuf, (Stamp, Parsed)>;
static PARSED: LazyLock<Mutex<ParsedFiles>> = LazyLock::new(Default::default);

fn metrics_path(root: &Path, run: &RunRecord) -> PathBuf {
    run.dir(root).join("metrics.jsonl")
}

/// The run's metric rows; `Ok(None)` when it logged none.
fn read_rows(path: &Path) -> Result<Option<Arc<Vec<Row>>>, String> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(None);
    };
    let stamp = (
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        meta.len(),
    );
    let mut parsed = PARSED.lock().map_err(|_| "the metrics cache is unusable")?;
    if let Some((_, rows)) = parsed.get(path).filter(|(seen, _)| *seen == stamp) {
        return rows.clone().map(Some);
    }
    let rows = parse_file(path);
    parsed.insert(path.to_path_buf(), (stamp, rows.clone()));
    rows.map(Some)
}

/// The rows of one metrics file, or what is wrong with it in the researcher's words.
fn parse_file(path: &Path) -> Parsed {
    let text = std::fs::read_to_string(path)
        .map_err(|err| format!("The measurements file could not be read: {err}."))?;
    metrics::parse(&text).map(Arc::new).map_err(|bad| {
        format!(
            "Line {} of the measurements is not readable, so they cannot be shown. Fix or remove that line in metrics.jsonl.",
            bad.line
        )
    })
}

fn kind_label(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Smoke => "Smoke run",
        RunKind::Full => "Full run",
    }
}

fn status_of(state: RunState) -> (RunStatus, String) {
    match state {
        RunState::Running => (RunStatus::Running, "Running".to_string()),
        RunState::Finished(0) => (RunStatus::Succeeded, "Succeeded".to_string()),
        RunState::Finished(code) => (RunStatus::Failed, format!("Failed (exit {code})")),
    }
}

/// When the exit code was written, i.e. when the run ended.
fn ended_at(root: &Path, run: &RunRecord) -> Option<f64> {
    let modified = std::fs::metadata(run.dir(root).join("exit_code"))
        .ok()?
        .modified()
        .ok()?;
    let since = modified.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    Some(since.as_secs_f64())
}

fn code_version(environment: &serde_json::Value) -> Option<String> {
    let rev = environment["git_rev"].as_str()?;
    let short: String = rev.chars().take(7).collect();
    Some(if environment["git_dirty"].as_bool() == Some(true) {
        format!("{short} with uncommitted changes")
    } else {
        short
    })
}

pub fn run_card(
    root: &Path,
    run: &RunRecord,
    targets: &BTreeMap<String, Target>,
    manifest: Option<&WorkflowManifest>,
) -> RunCard {
    let (status, status_label) = status_of(run.local_state(root));
    let target = targets.get(&run.target);
    let folder = run.dir(root);
    let (rows, metrics_error) = match read_rows(&metrics_path(root, run)) {
        Ok(rows) => (rows, None),
        Err(err) => (None, Some(err)),
    };
    let rows: &[Row] = rows.as_deref().map_or(&[], Vec::as_slice);
    RunCard {
        run: run.run.clone(),
        kind: kind_label(run.kind).to_string(),
        target: run.target.clone(),
        target_label: target.and_then(|target| target.label.clone()),
        target_kind: target.map(|target| target.kind.label().to_string()),
        status,
        status_label,
        started: run.started_ms as f64 / 1000.0,
        ended: ended_at(root, run),
        job_id: run.job_id.clone(),
        code_version: code_version(&run.environment),
        gpu: run.environment["gpu"].as_str().map(str::to_string),
        epoch: last_epoch(rows),
        folder: folder
            .strip_prefix(root)
            .unwrap_or(&folder)
            .display()
            .to_string(),
        metrics: groups(rows),
        metric_rows: rows.len() as u32,
        chartable: chartable(rows),
        metrics_error,
        workflow_revision: run.workflow_revision,
        superseded: manifest.and_then(|manifest| superseded(manifest, run)),
        changed_files: changed_files(root, run),
    }
}

/// The run's files that differ from its fingerprint (empty when intact or not sealed yet).
fn changed_files(root: &Path, run: &RunRecord) -> Vec<String> {
    match hlab_core::runs::fingerprint::verify(root, run) {
        Ok(hlab_core::runs::fingerprint::Verdict::Changed(files)) => files,
        Ok(_) => Vec::new(),
        Err(err) => vec![format!("(could not check: {err})")],
    }
}

/// Why a run's results no longer count: its substep changed in a later revision than
/// the one it was started under.
fn superseded(manifest: &WorkflowManifest, run: &RunRecord) -> Option<String> {
    let counts_from = manifest.results_count_from(&run.card);
    if run.workflow_revision >= counts_from {
        return None;
    }
    let what = match manifest.retired_task(&run.card) {
        Some(retired) if retired.verdict == Verdict::Replace => "replaced",
        Some(_) => "removed from the workflow",
        None => match manifest
            .substep_of_task(&run.card)
            .and_then(|substep| manifest.changes.get(&substep.id))
            .map(|change| change.change)
        {
            Some(ChangeKind::OutOfDate) => "made out of date",
            _ => "redone",
        },
    };
    Some(format!(
        "From revision {}: this substep was {what} in revision {counts_from}, so these results no longer count.",
        run.workflow_revision
    ))
}

pub fn runs_of(root: &Path, card_id: &str, card_title: &str) -> Result<RunsView, String> {
    let records = record::list(root, card_id).map_err(|err| err.to_string())?;
    // Without a readable manifest the runs still show, only without their revision notes.
    let manifest = hlab_core::project::plan::load_manifest(root).ok().flatten();
    let (targets, targets_error) = match targets::load_for(root) {
        Ok(targets) => (targets, None),
        Err(err) => (BTreeMap::new(), Some(err.to_string())),
    };
    let runs = records
        .iter()
        .rev()
        .map(|run| run_card(root, run, &targets, manifest.as_ref()))
        .collect();
    Ok(RunsView {
        card_id: Some(card_id.to_string()),
        card_title: card_title.to_string(),
        runs,
        targets_error,
    })
}

pub fn no_card() -> RunsView {
    RunsView {
        card_id: None,
        card_title: String::new(),
        runs: Vec::new(),
        targets_error: None,
    }
}

/// A run's folder, checked to belong to the card.
pub fn run_folder(root: &Path, card_id: &str, run: &str) -> Result<PathBuf, String> {
    record::list(root, card_id)
        .map_err(|err| err.to_string())?
        .into_iter()
        .find(|record| record.run == run)
        .map(|record| record.dir(root))
        .ok_or_else(|| format!("Run {run} is not one of {card_id}'s runs"))
}

pub fn charts_of(root: &Path, card_id: &str, run: &str) -> Result<RunCharts, String> {
    let folder = run_folder(root, card_id, run)?;
    let rows = read_rows(&folder.join("metrics.jsonl"))?;
    Ok(RunCharts {
        run: run.to_string(),
        charts: rows.map_or_else(Vec::new, |rows| charts(&rows)),
    })
}

#[cfg(test)]
#[path = "runs_tests.rs"]
mod tests;
