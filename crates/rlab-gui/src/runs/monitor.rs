//! A background thread that samples the GPU and follows runs, so the studio never waits
//! on `nvidia-smi`, `ssh` or `rsync`.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use rlab_core::project::Project;
use rlab_core::runs::gpu::{self, GpuSample};
use rlab_core::runs::{record, runner};
use rlab_core::types::RunState;

const TICK: Duration = Duration::from_secs(4);
const HISTORY: usize = 60;

pub enum Report {
    Gpu(Vec<GpuSample>),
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
}

impl Monitor {
    pub fn start(root: PathBuf, ctx: egui::Context) -> Monitor {
        let (sender, reports) = mpsc::channel();
        std::thread::spawn(move || watch(&root, &sender, &ctx));
        Monitor {
            reports,
            gpu: None,
            util_history: VecDeque::new(),
            mem_history: VecDeque::new(),
        }
    }

    /// Take the reports that arrived since the last frame. Finished runs are returned
    /// for the studio to act on.
    pub fn drain(&mut self) -> Vec<(String, String, i32)> {
        let mut finished = Vec::new();
        for report in self.reports.try_iter().collect::<Vec<_>>() {
            match report {
                Report::Gpu(samples) => self.record_gpu(samples),
                Report::RunFinished { card, run, code } => finished.push((card, run, code)),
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

fn watch(root: &std::path::Path, sender: &Sender<Report>, ctx: &egui::Context) {
    let mut known: HashMap<(String, String), RunState> = HashMap::new();
    loop {
        if sender.send(Report::Gpu(gpu::sample(None))).is_err() {
            return;
        }
        for (card, run, code) in newly_finished(root, &mut known) {
            if sender
                .send(Report::RunFinished { card, run, code })
                .is_err()
            {
                return;
            }
        }
        ctx.request_repaint();
        std::thread::sleep(TICK);
    }
}

/// Runs that were running last time and have finished now. Runs that were already
/// finished when the studio started are not reported.
fn newly_finished(
    root: &std::path::Path,
    known: &mut HashMap<(String, String), RunState>,
) -> Vec<(String, String, i32)> {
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
            let state = runner::refresh(root, &run).unwrap_or(RunState::Running);
            if let (Some(RunState::Running), RunState::Finished(code)) = (previous, state) {
                finished.push((key.0.clone(), key.1.clone(), code));
            }
            known.insert(key, state);
        }
    }
    finished
}
