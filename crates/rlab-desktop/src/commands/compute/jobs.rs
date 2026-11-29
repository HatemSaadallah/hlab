//! One Slurm account's jobs: running and waiting ones (Assay's linked to the card whose run
//! they are), and recent finished ones.

use rlab_core::compute::slurm::{FinishedJob, Job};
use serde::Serialize;

use super::view::CardRef;
use super::words::{duration_words, time_used, wait_reason};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum JobState {
    Running,
    Waiting,
    Other,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    pub id: String,
    pub name: String,
    pub state: JobState,
    pub state_label: String,
    /// The card whose run this is; `None` for jobs started outside rlab.
    pub card_id: Option<String>,
    pub card_title: Option<String>,
    pub elapsed: String,
    pub time_limit: String,
    /// How far a running job is through its time limit, 0 to 1.
    pub time_used: Option<f64>,
    /// "1 × 4g.40gb", or empty when it asks for no GPU.
    pub gpus: String,
    pub cpus: u32,
    pub node: Option<String>,
    pub waiting_for: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RecentJob {
    pub id: String,
    pub name: String,
    pub state_label: String,
    pub succeeded: bool,
    pub elapsed: String,
    pub resources: String,
}

/// Assay names a Slurm job `<card id>-<run>`; the longest card id that fits wins.
pub fn card_of<'a>(job_name: &str, cards: &'a [CardRef]) -> Option<&'a CardRef> {
    cards
        .iter()
        .filter(|card| {
            job_name == card.id
                || job_name
                    .strip_prefix(card.id.as_str())
                    .is_some_and(|rest| rest.starts_with('-'))
        })
        .max_by_key(|card| card.id.len())
}

/// "1 × 4g.40gb" or "2 GPUs" from a `%b` request such as `gres/gpu:4g.40gb:1`.
fn gpu_request(gres: &str) -> String {
    let parts: Vec<String> = gres
        .split(',')
        .filter(|item| item.contains("gpu"))
        .map(|item| {
            let fields: Vec<&str> = item.split(':').collect();
            let count = fields.last().and_then(|n| n.parse::<u32>().ok());
            match (fields.as_slice(), count) {
                ([_, kind, _], Some(count)) => format!("{count} × {kind}"),
                (_, Some(1)) => "1 GPU".to_string(),
                (_, Some(count)) => format!("{count} GPUs"),
                (_, None) => "1 GPU".to_string(),
            }
        })
        .collect();
    parts.join(", ")
}

fn state_label(state: &str) -> String {
    let word = state
        .split_whitespace()
        .next()
        .unwrap_or(state)
        .to_lowercase();
    let mut letters = word.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

pub fn job_view(job: &Job, cards: &[CardRef]) -> JobView {
    let (state, label) = match job.state.as_str() {
        "RUNNING" => (JobState::Running, "Running".to_string()),
        "PENDING" => (JobState::Waiting, "Waiting".to_string()),
        other => (JobState::Other, state_label(other)),
    };
    let card = card_of(&job.name, cards);
    let running = state == JobState::Running;
    JobView {
        id: job.id.clone(),
        name: job.name.clone(),
        state,
        state_label: label,
        card_id: card.map(|card| card.id.clone()),
        card_title: card.map(|card| card.title.clone()),
        elapsed: duration_words(&job.elapsed),
        time_limit: duration_words(&job.limit),
        time_used: running
            .then(|| time_used(&job.elapsed, &job.limit))
            .flatten(),
        gpus: gpu_request(&job.gres),
        cpus: job.cpus,
        node: running.then(|| job.where_or_why.clone()),
        waiting_for: (state == JobState::Waiting).then(|| wait_reason(&job.where_or_why)),
    }
}

pub fn recent(job: &FinishedJob) -> RecentJob {
    RecentJob {
        id: job.id.clone(),
        name: job.name.clone(),
        state_label: state_label(&job.state),
        succeeded: job.state == "COMPLETED",
        elapsed: duration_words(&job.elapsed),
        resources: job.resources.clone(),
    }
}
