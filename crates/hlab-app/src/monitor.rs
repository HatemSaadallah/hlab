//! A background thread that samples the GPU and follows runs, so the studio never waits
//! on `nvidia-smi`, `ssh` or `rsync`.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use hlab_core::runs::gpu::{self, GpuSample};
use hlab_core::runs::{record, runner};

use crate::Waker;
use hlab_core::types::RunState;

const TICK: Duration = Duration::from_secs(4);
/// How often a run on another machine is looked at: each look syncs its folder over ssh,
/// and its jobs run for hours, so every tick would only load the cluster and the network.
const REMOTE_EVERY: Duration = Duration::from_secs(30);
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
    /// Cards whose plan is being reviewed now.
    Reviewing(Vec<String>),
    /// A card's plan review ended.
    ReviewFinished(String),
}

pub struct Monitor {
    reports: Receiver<Report>,
    pub gpu: Option<GpuSample>,
    pub util_history: VecDeque<f32>,
    pub mem_history: VecDeque<f32>,
    /// Runs still going at the last look, as (card, run).
    pub running: Vec<(String, String)>,
    /// Cards whose plan was being reviewed at the last look.
    pub reviewing: Vec<String>,
    /// Plan reviews that ended since [`Monitor::take_finished_reviews`].
    finished_reviews: Vec<String>,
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
            reviewing: Vec::new(),
            finished_reviews: Vec::new(),
        }
    }

    /// Cards whose plan review ended since the last call.
    pub fn take_finished_reviews(&mut self) -> Vec<String> {
        std::mem::take(&mut self.finished_reviews)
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
                Report::Reviewing(cards) => self.reviewing = cards,
                Report::ReviewFinished(card) => self.finished_reviews.push(card),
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
    let mut looked: HashMap<(String, String), Instant> = HashMap::new();
    let mut baseline = true;
    let mut reviewing: Vec<String> = Vec::new();
    loop {
        if sender.send(Report::Gpu(gpu::sample(None))).is_err() {
            return;
        }
        let finished = newly_finished(root, &mut known, &mut looked, baseline);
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
        let now = hlab_core::checker::plan_review::cards_reviewing(root);
        for card in ended(&reviewing, &now) {
            if sender.send(Report::ReviewFinished(card)).is_err() {
                return;
            }
        }
        reviewing = now;
        if sender.send(Report::Reviewing(reviewing.clone())).is_err() {
            return;
        }
        waker();
        std::thread::sleep(TICK);
    }
}

/// Cards reviewed at the last look and not now.
fn ended(before: &[String], now: &[String]) -> Vec<String> {
    before
        .iter()
        .filter(|card| !now.contains(card))
        .cloned()
        .collect()
}

/// Runs that have finished since the last look. The first look (`baseline`) only notes
/// what exists: runs that had finished before the studio started are not reported. After
/// that, a run is reported once, whether it was seen running or appeared already
/// finished: a short smoke run can start and end between two looks.
fn newly_finished(
    root: &std::path::Path,
    known: &mut HashMap<(String, String), RunState>,
    looked: &mut HashMap<(String, String), Instant>,
    baseline: bool,
) -> Vec<(String, String, i32)> {
    // A project that cannot be read right now (e.g. mid-write) is looked at next tick.
    // The run folders alone say which cards have runs: parsing every card each tick
    // cost more than the runs themselves.
    let mut finished = Vec::new();
    for card in record::cards_with_runs(root) {
        let Ok(runs) = record::list(root, &card) else {
            continue;
        };
        for run in runs {
            let key = (card.clone(), run.run.clone());
            let previous = known.get(&key).copied();
            if previous.is_some_and(|state| state != RunState::Running) {
                continue;
            }
            if !due(&run, looked.get(&key).copied(), Instant::now()) {
                continue;
            }
            looked.insert(key.clone(), Instant::now());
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

/// Whether `run` should be looked at now: a local run every tick, a run elsewhere at most
/// every [`REMOTE_EVERY`] (and at once when it has not been looked at yet).
fn due(run: &record::RunRecord, last: Option<Instant>, now: Instant) -> bool {
    if run.target == hlab_core::runs::targets::LOCAL {
        return true;
    }
    last.is_none_or(|at| now.duration_since(at) >= REMOTE_EVERY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_run(root: &std::path::Path, card: &str, run: &str, exit_code: Option<i32>) {
        let record = record::RunRecord {
            run: run.to_string(),
            card: card.to_string(),
            kind: hlab_core::types::RunKind::Smoke,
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
        hlab_core::project::scaffold::init(dir.path(), None).unwrap();
        let kind = hlab_core::types::Kind::Experiment;
        let card = hlab_core::project::scaffold::new_card(dir.path(), kind, "Toy", None).unwrap();
        (dir, card.meta.id)
    }

    #[test]
    fn a_run_that_starts_and_ends_between_two_looks_is_reported() {
        let (dir, card) = project_with_card();
        let mut known = HashMap::new();
        assert!(newly_finished(dir.path(), &mut known, &mut HashMap::new(), true).is_empty());
        write_run(dir.path(), &card, "r1", Some(0));
        let finished = newly_finished(dir.path(), &mut known, &mut HashMap::new(), false);
        assert_eq!(finished, [(card.clone(), "r1".to_string(), 0)]);
        assert!(newly_finished(dir.path(), &mut known, &mut HashMap::new(), false).is_empty());
    }

    #[test]
    fn runs_finished_before_the_studio_started_are_not_reported() {
        let (dir, card) = project_with_card();
        write_run(dir.path(), &card, "r1", Some(1));
        let mut known = HashMap::new();
        assert!(newly_finished(dir.path(), &mut known, &mut HashMap::new(), true).is_empty());
        assert!(newly_finished(dir.path(), &mut known, &mut HashMap::new(), false).is_empty());
    }

    #[test]
    fn a_run_seen_running_is_reported_when_it_ends() {
        let (dir, card) = project_with_card();
        write_run(dir.path(), &card, "r1", None);
        let mut known = HashMap::new();
        assert!(newly_finished(dir.path(), &mut known, &mut HashMap::new(), true).is_empty());
        write_run(dir.path(), &card, "r1", Some(2));
        assert_eq!(
            newly_finished(dir.path(), &mut known, &mut HashMap::new(), false),
            [(card, "r1".to_string(), 2)]
        );
    }
}

#[cfg(test)]
mod cadence_tests {
    use super::*;

    fn run_on(target: &str) -> record::RunRecord {
        record::RunRecord {
            run: "r1".to_string(),
            card: "e0001".to_string(),
            kind: hlab_core::types::RunKind::Full,
            target: target.to_string(),
            started_ms: 0,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        }
    }

    #[test]
    fn a_local_run_is_looked_at_every_tick() {
        let now = Instant::now();
        assert!(due(&run_on("local"), Some(now), now));
    }

    #[test]
    fn a_remote_run_is_looked_at_once_then_every_half_minute() {
        let now = Instant::now();
        let remote = run_on("cluster");
        assert!(due(&remote, None, now));
        assert!(!due(&remote, Some(now), now + Duration::from_secs(10)));
        assert!(due(&remote, Some(now), now + REMOTE_EVERY));
    }

    #[test]
    fn a_review_is_reported_ended_once_its_card_stops_being_reviewed() {
        let before = vec!["a".to_string(), "b".to_string()];
        assert_eq!(ended(&before, &["b".to_string()]), ["a"]);
        assert!(ended(&[], &["a".to_string()]).is_empty());
    }
}
