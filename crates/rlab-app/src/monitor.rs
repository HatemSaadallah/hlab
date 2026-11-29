//! A background thread that samples the GPU and follows runs, so the studio never waits
//! on `nvidia-smi`, `ssh` or `rsync`.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use rlab_core::project::Project;
use rlab_core::runs::gpu::{self, GpuSample};
use rlab_core::runs::{record, runner};

use crate::Waker;
use rlab_core::types::RunState;

const TICK: Duration = Duration::from_secs(4);
const HISTORY: usize = 60;

pub enum Report {
    Gpu(Vec<GpuSample>),
    /// Every run still going, as (card, run).
    Running(Vec<(String, String)>),
    RunFinished {
        card: String,
        run: String,
        code: i32,
    },
}

pub struct Monitor {
    reports: Receiver<Report>,
    pub gpu: Option<GpuSample>,
    pub util_history: VecDeque<f32>,
    pub mem_history: VecDeque<f32>,
    /// Runs still going at the last look, as (card, run).
    pub running: Vec<(String, String)>,
}

impl Monitor {
    pub fn start(root: PathBuf, waker: Waker) -> Monitor {
        let (sender, reports) = mpsc::channel();
        std::thread::spawn(move || watch(&root, &sender, &waker));
        Monitor {
            reports,
            gpu: None,
            util_history: VecDeque::new(),
            mem_history: VecDeque::new(),
            running: Vec::new(),
        }
    }

    /// The runs of `card` still going at the last look.
    pub fn running_runs(&self, card: &str) -> Vec<&str> {
        self.running
            .iter()
            .filter(|(owner, _)| owner == card)
            .map(|(_, run)| run.as_str())
            .collect()
    }

    /// Take the reports that arrived since the last frame. Finished runs are returned
    /// for the studio to act on.
    pub fn drain(&mut self) -> Vec<(String, String, i32)> {
        let mut finished = Vec::new();
        for report in self.reports.try_iter().collect::<Vec<_>>() {
            match report {
                Report::Gpu(samples) => self.record_gpu(samples),
                Report::RunFinished { card, run, code } => finished.push((card, run, code)),
                Report::Running(running) => self.running = running,
            }
        }
        finished
    }

    fn record_gpu(&mut self, samples: Vec<GpuSample>) {
        self.gpu = samples.into_iter().next();
        let Some(sample) = &self.gpu else {
            return;
        };
        push_capped(&mut self.util_history, sample.util_percent);
        push_capped(
            &mut self.mem_history,
            sample.mem_used_mib / sample.mem_total_mib.max(1.0) * 100.0,
        );
    }
}

fn push_capped(history: &mut VecDeque<f32>, value: f32) {
    if history.len() == HISTORY {
        history.pop_front();
    }
    history.push_back(value);
}

fn watch(root: &std::path::Path, sender: &Sender<Report>, waker: &Waker) {
    let mut known: HashMap<(String, String), RunState> = HashMap::new();
    let mut baseline = true;
    loop {
        if sender.send(Report::Gpu(gpu::sample(None))).is_err() {
            return;
        }
        let finished = newly_finished(root, &mut known, baseline);
        baseline = false;
        let mut running: Vec<(String, String)> = known
            .iter()
            .filter(|(_, state)| **state == RunState::Running)
            .map(|(key, _)| key.clone())
            .collect();
        running.sort();
        if sender.send(Report::Running(running)).is_err() {
            return;
        }
        for (card, run, code) in finished {
            if sender
                .send(Report::RunFinished { card, run, code })
                .is_err()
            {
                return;
            }
        }
        waker();
        std::thread::sleep(TICK);
    }
}

/// Runs that have finished since the last look. The first look (`baseline`) only notes
/// what exists: runs that had finished before the studio started are not reported. After
/// that, a run is reported once, whether it was seen running or appeared already
/// finished: a short smoke run can start and end between two looks.
fn newly_finished(
    root: &std::path::Path,
    known: &mut HashMap<(String, String), RunState>,
    baseline: bool,
) -> Vec<(String, String, i32)> {
    // A project that cannot be read right now (e.g. mid-write) is looked at next tick.
    let Ok(project) = Project::load(root) else {
        return Vec::new();
    };
    let mut finished = Vec::new();
    for card in &project.cards {
        let Ok(runs) = record::list(root, &card.meta.id) else {
            continue;
        };
        for run in runs {
            let key = (card.meta.id.clone(), run.run.clone());
            let previous = known.get(&key).copied();
            if previous.is_some_and(|state| state != RunState::Running) {
                continue;
            }
            // A remote state that cannot be fetched now counts as still running.
            let state = runner::refresh(root, &run).unwrap_or(RunState::Running);
            if let RunState::Finished(code) = state
                && !baseline
            {
                finished.push((key.0.clone(), key.1.clone(), code));
            }
            known.insert(key, state);
        }
    }
    finished
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_run(root: &std::path::Path, card: &str, run: &str, exit_code: Option<i32>) {
        let record = record::RunRecord {
            run: run.to_string(),
            card: card.to_string(),
            kind: rlab_core::types::RunKind::Smoke,
            target: "local".to_string(),
            started_ms: 0,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        record.save(root).unwrap();
        if let Some(code) = exit_code {
            std::fs::write(record.dir(root).join("exit_code"), code.to_string()).unwrap();
        }
    }

    fn project_with_card() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        rlab_core::project::scaffold::init(dir.path(), None).unwrap();
        let kind = rlab_core::types::Kind::Experiment;
        let card = rlab_core::project::scaffold::new_card(dir.path(), kind, "Toy", None).unwrap();
        (dir, card.meta.id)
    }

    #[test]
    fn a_run_that_starts_and_ends_between_two_looks_is_reported() {
        let (dir, card) = project_with_card();
        let mut known = HashMap::new();
        assert!(newly_finished(dir.path(), &mut known, true).is_empty());
        write_run(dir.path(), &card, "r1", Some(0));
        let finished = newly_finished(dir.path(), &mut known, false);
        assert_eq!(finished, [(card.clone(), "r1".to_string(), 0)]);
        assert!(newly_finished(dir.path(), &mut known, false).is_empty());
    }

    #[test]
    fn runs_finished_before_the_studio_started_are_not_reported() {
        let (dir, card) = project_with_card();
        write_run(dir.path(), &card, "r1", Some(1));
        let mut known = HashMap::new();
        assert!(newly_finished(dir.path(), &mut known, true).is_empty());
        assert!(newly_finished(dir.path(), &mut known, false).is_empty());
    }

    #[test]
    fn a_run_seen_running_is_reported_when_it_ends() {
        let (dir, card) = project_with_card();
        write_run(dir.path(), &card, "r1", None);
        let mut known = HashMap::new();
        assert!(newly_finished(dir.path(), &mut known, true).is_empty());
        write_run(dir.path(), &card, "r1", Some(2));
        assert_eq!(
            newly_finished(dir.path(), &mut known, false),
            [(card, "r1".to_string(), 2)]
        );
    }
}
