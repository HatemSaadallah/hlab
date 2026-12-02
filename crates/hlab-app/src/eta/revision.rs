//! What a workflow revision does to the time left: the ETA as the workflow stands and as
//! the change would leave it, from the same per-substep estimates, with redone, new and
//! out-of-date substeps starting over. And what earlier runs of the work that reruns
//! took on remote machines, as a guide to the cluster time rerunning it costs.

use std::collections::{HashMap, HashSet};

use hlab_core::project::Project;
use hlab_core::project::plan::revision::RevisionDiff;
use hlab_core::project::plan::{Proposal, WorkflowManifest};
use hlab_core::runs::{record, targets};
use hlab_core::types::{ChangeKind, RunKind, StepKind, TargetKind};

use super::remaining::{Planned, eta_of};
use crate::graph::SubstepStatus;

#[derive(Debug, Clone, PartialEq)]
pub struct RevisionEstimate {
    /// Minutes left as the workflow stands; `None` when nothing is left.
    pub minutes_now: Option<f64>,
    /// Minutes left after the change; `None` when nothing would be left.
    pub minutes_after: Option<f64>,
    /// Substeps of the changed workflow with no estimate of any kind, left out.
    pub unknown_after: usize,
    /// Hours that earlier full runs of the redone and out-of-date run substeps used on
    /// remote targets. A Slurm job holds one GPU slice unless its target asks for more,
    /// so these read as slice-hours.
    pub cluster_hours: f64,
    pub cluster_runs: usize,
}

pub fn revision_estimate(
    before: &WorkflowManifest,
    after: &Proposal,
    diff: &RevisionDiff,
    project: &Project,
    statuses: &HashMap<String, SubstepStatus>,
    slots: usize,
    now_ms: u64,
) -> hlab_core::Result<RevisionEstimate> {
    let now = Planned {
        proposal: &before.proposal,
        tasks: &before.tasks,
        statuses,
        fresh: &HashSet::new(),
    };
    let fresh: HashSet<String> = diff
        .entries
        .iter()
        .filter(|entry| starts_over(entry.change))
        .map(|entry| entry.substep.clone())
        .collect();
    let changed = Planned {
        proposal: after,
        tasks: &before.tasks,
        statuses,
        fresh: &fresh,
    };
    let eta_now = eta_of(&now, project, slots, now_ms)?;
    let eta_after = eta_of(&changed, project, slots, now_ms)?;
    let (cluster_hours, cluster_runs) = earlier_cluster_runs(project, after, diff);
    Ok(RevisionEstimate {
        minutes_now: eta_now.map(|eta| eta.minutes_left),
        unknown_after: eta_after.as_ref().map_or(0, |eta| eta.unknown),
        minutes_after: eta_after.map(|eta| eta.minutes_left),
        cluster_hours,
        cluster_runs,
    })
}

fn starts_over(change: ChangeKind) -> bool {
    matches!(
        change,
        ChangeKind::Redo | ChangeKind::New | ChangeKind::OutOfDate
    )
}

/// Hours and count of earlier full runs, on remote targets, of the run substeps that
/// rerun. A target that is no longer configured counts as remote unless it is `local`.
fn earlier_cluster_runs(project: &Project, after: &Proposal, diff: &RevisionDiff) -> (f64, usize) {
    let root = &project.root;
    let configured = targets::load_for(root).unwrap_or_default();
    let remote = |name: &str| {
        configured
            .get(name)
            .map_or(name != "local", |target| target.kind != TargetKind::Local)
    };
    let mut hours = 0.0;
    let mut runs = 0;
    for entry in &diff.entries {
        let reruns = matches!(entry.change, ChangeKind::Redo | ChangeKind::OutOfDate);
        let is_run = after
            .substep(&entry.substep)
            .is_some_and(|substep| substep.kind == StepKind::Run);
        let (true, true, Some(task)) = (reruns, is_run, &entry.task) else {
            continue;
        };
        for run in record::list(root, task).unwrap_or_default() {
            if run.kind == RunKind::Full && remote(&run.target) {
                hours += record::hours_used(root, &run);
                runs += 1;
            }
        }
    }
    (hours, runs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hlab_core::project::plan::revision::DiffEntry;
    use hlab_core::types::Status;

    fn substep(id: &str, depends_on: &[&str], minutes: u32) -> serde_json::Value {
        serde_json::json!({ "id": id, "title": id, "kind": "work", "depends_on": depends_on, "estimate_minutes": minutes })
    }

    fn proposal(substeps: Vec<serde_json::Value>) -> Proposal {
        serde_json::from_value(serde_json::json!({
            "title": "T", "kind": "experiment",
            "phases": [{ "id": "main", "title": "Main", "substeps": substeps }]
        }))
        .unwrap()
    }

    fn entry(substep: &str, change: ChangeKind) -> DiffEntry {
        DiffEntry {
            substep: substep.to_string(),
            title: substep.to_string(),
            major: "main".to_string(),
            change,
            reason: String::new(),
            task: None,
            status: Some(Status::Done),
            started: true,
            replaced_by: Vec::new(),
            because_of: Vec::new(),
            dependencies_dropped: Vec::new(),
            dependencies_added: Vec::new(),
        }
    }

    #[test]
    fn redoing_finished_work_adds_its_planned_time_back() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project {
            root: dir.path().to_path_buf(),
            cards: Vec::new(),
        };
        let workflow = proposal(vec![
            substep("data", &[], 30),
            substep("train", &["data"], 60),
        ]);
        let before = WorkflowManifest {
            id: "workflow-x".to_string(),
            prompt: String::new(),
            proposal: workflow.clone(),
            tasks: [("data", "e1"), ("train", "e2")]
                .map(|(substep, task)| (substep.to_string(), task.to_string()))
                .into(),
            revision: 1,
            retired: Vec::new(),
            changes: Default::default(),
        };
        let statuses: HashMap<String, SubstepStatus> = [
            ("data".to_string(), SubstepStatus::Done),
            ("train".to_string(), SubstepStatus::Ready),
        ]
        .into();
        let diff = RevisionDiff {
            entries: vec![
                entry("data", ChangeKind::Redo),
                entry("train", ChangeKind::Unchanged),
            ],
        };
        let estimate =
            revision_estimate(&before, &workflow, &diff, &project, &statuses, 2, 0).unwrap();
        assert_eq!(estimate.minutes_now, Some(60.0));
        assert_eq!(estimate.minutes_after, Some(90.0));
        assert_eq!(estimate.cluster_runs, 0);
    }

    #[test]
    fn rerunning_a_run_substep_counts_what_its_earlier_cluster_runs_used() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project {
            root: dir.path().to_path_buf(),
            cards: Vec::new(),
        };
        let mut train = substep("train", &[], 60);
        train["kind"] = serde_json::json!("run");
        let workflow = proposal(vec![train]);
        let hour_ms = 3_600_000;
        for (run, target) in [("r1", "hpc"), ("r2", "local")] {
            let json = serde_json::json!({ "run": run, "card": "e2", "kind": "full", "target": target, "started_ms": 1 });
            let record: record::RunRecord = serde_json::from_value(json).unwrap();
            record.save(dir.path()).unwrap();
            let exit = record.dir(dir.path()).join("exit_code");
            std::fs::write(&exit, "0").unwrap();
            let ended = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1 + 2 * hour_ms);
            std::fs::File::options()
                .write(true)
                .open(&exit)
                .unwrap()
                .set_modified(ended)
                .unwrap();
        }
        let mut redo = entry("train", ChangeKind::Redo);
        redo.task = Some("e2".to_string());
        let diff = RevisionDiff {
            entries: vec![redo],
        };
        let (hours, runs) = earlier_cluster_runs(&project, &workflow, &diff);
        assert_eq!(runs, 1, "the run on this computer is not cluster time");
        assert!((hours - 2.0).abs() < 1e-6, "{hours}");
    }
}
