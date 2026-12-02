//! What is running on each compute item right now: the runs the run monitor last saw
//! going, grouped by the target their record names, split into running and waiting in a
//! Slurm queue. The Compute tab's badge, each item's
//! count and its "Running here" list all come from this.

use std::collections::BTreeMap;
use std::path::Path;

use hlab_core::runs::record::{self, RunRecord};
use hlab_core::runs::targets;
use serde::Serialize;
use tauri::State;

use super::catalog::Item;
use crate::engine::Engine;

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RunningRun {
    pub card_id: String,
    pub card_title: String,
    pub run: String,
    /// "Smoke run" or "Full run".
    pub kind_label: String,
    /// Unix seconds.
    pub started_unix: u32,
    /// The Slurm job, for runs on a Slurm target.
    pub job_id: Option<String>,
    /// Its Slurm job is still waiting in the queue.
    pub waiting: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ItemRuns {
    /// The compute item's key, as the Compute list names it (`target:hpc`, `local`).
    pub key: String,
    pub running: u32,
    pub waiting: u32,
    pub runs: Vec<RunningRun>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ComputeRunning {
    pub running: u32,
    pub waiting: u32,
    /// Only items with something running, in key order.
    pub items: Vec<ItemRuns>,
}

/// The compute item a run's target belongs to.
fn item_key(target: &str) -> String {
    if target == targets::LOCAL {
        Item::Local.key()
    } else if target == targets::HF {
        Item::HuggingFace.key()
    } else {
        Item::Target(target.to_string()).key()
    }
}

fn running_run(record: &RunRecord, card_title: &str, waiting: bool) -> RunningRun {
    let kind_label = match record.kind {
        hlab_core::types::RunKind::Smoke => "Smoke run",
        hlab_core::types::RunKind::Full => "Full run",
    };
    RunningRun {
        card_id: record.card.clone(),
        card_title: card_title.to_string(),
        run: record.run.clone(),
        kind_label: kind_label.to_string(),
        started_unix: u32::try_from(record.started_ms / 1000).unwrap_or(u32::MAX),
        job_id: record.job_id.clone(),
        waiting,
    }
}

/// One run the monitor saw going: its record, its card's title, and whether its Slurm job
/// still waits in the queue.
pub struct Seen {
    pub record: RunRecord,
    pub title: String,
    pub waiting: bool,
}

fn count(runs: &[RunningRun], waiting: bool) -> u32 {
    runs.iter().filter(|run| run.waiting == waiting).count() as u32
}

/// Group running runs by compute item, oldest first in each.
pub fn group(seen: &[Seen]) -> ComputeRunning {
    let mut by_key: BTreeMap<String, Vec<RunningRun>> = BTreeMap::new();
    for run in seen {
        let runs = by_key.entry(item_key(&run.record.target)).or_default();
        runs.push(running_run(&run.record, &run.title, run.waiting));
    }
    let items: Vec<ItemRuns> = by_key
        .into_iter()
        .map(|(key, mut runs)| {
            runs.sort_by_key(|run| run.started_unix);
            ItemRuns {
                key,
                running: count(&runs, false),
                waiting: count(&runs, true),
                runs,
            }
        })
        .collect();
    ComputeRunning {
        running: items.iter().map(|item| item.running).sum(),
        waiting: items.iter().map(|item| item.waiting).sum(),
        items,
    }
}

fn read_record(root: &Path, card: &str, run: &str) -> Option<RunRecord> {
    let path = record::run_dir(root, card, run).join("run.json");
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// What runs where right now.
#[tauri::command]
#[specta::specta]
pub async fn compute_running(engine: State<'_, Engine>) -> Result<ComputeRunning, String> {
    let (root, running) = engine
        .read(|workspace| {
            let running: Vec<(String, String, String)> = workspace
                .monitor
                .iter()
                .flat_map(|monitor| &monitor.running)
                .map(|(card, run)| {
                    let title = workspace
                        .project
                        .as_ref()
                        .and_then(|project| project.card(card))
                        .map_or_else(|| card.clone(), |found| found.meta.title.clone());
                    (card.clone(), run.clone(), title)
                })
                .collect();
            (workspace.root.clone(), running)
        })
        .await?;
    let records = tauri::async_runtime::spawn_blocking(move || {
        running
            .iter()
            .filter_map(|(card, run, title)| {
                let record = read_record(&root, card, run)?;
                let waiting = record.waiting_in_queue(&root);
                Some(Seen {
                    record,
                    title: title.clone(),
                    waiting,
                })
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|err| err.to_string())?;
    Ok(group(&records))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(card: &str, run: &str, target: &str, started_ms: u64) -> Seen {
        let record = RunRecord {
            run: run.to_string(),
            card: card.to_string(),
            kind: hlab_core::types::RunKind::Full,
            target: target.to_string(),
            started_ms,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        Seen {
            record,
            title: format!("Title of {card}"),
            waiting: false,
        }
    }

    #[test]
    fn runs_are_counted_per_compute_item_with_this_computer_under_local() {
        let mut queued = record("r0014", "r1", "hpc", 4_000);
        queued.waiting = true;
        let running = group(&[
            record("r0012", "r2", "hpc", 2_000),
            record("r0013", "r1", "hpc", 1_000),
            record("r0011", "r5", "local", 3_000),
            queued,
        ]);
        assert_eq!((running.running, running.waiting), (3, 1));
        assert_eq!((running.items[1].running, running.items[1].waiting), (2, 1));
        let keys: Vec<&str> = running.items.iter().map(|item| item.key.as_str()).collect();
        assert_eq!(
            keys,
            [Item::Local.key(), Item::Target("hpc".to_string()).key()]
        );
        let hpc = &running.items[1].runs;
        assert_eq!(
            (hpc[0].card_id.as_str(), hpc[1].card_id.as_str()),
            ("r0013", "r0012"),
            "oldest first"
        );
        assert_eq!(hpc[0].card_title, "Title of r0013");
        assert_eq!(hpc[0].kind_label, "Full run");
    }

    #[test]
    fn nothing_running_means_no_items_and_a_zero_total() {
        assert_eq!(group(&[]), ComputeRunning::default());
    }
}
