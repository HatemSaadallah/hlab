//! A rough ETA for the approved workflow, so the researcher always knows roughly when
//! it will be done. Each unfinished substep's remaining time comes from, in order:
//! its agent's own latest estimate (`update_eta`), the planner's estimate scaled by how
//! long finished substeps really took against theirs, or the median finished substep.
//! A schedule simulation then runs the remaining substeps in dependency order within the
//! session limit.

mod schedule;

use rlab_core::project::plan::Substep;
use rlab_core::project::trace::{TraceEvent, TraceKind};

use crate::graph::SubstepStatus;

/// The least time a started substep is assumed to still need, even when it has run
/// past its estimate: it is not done until it is checked.
const MIN_MINUTES_LEFT: f64 = 5.0;
/// Time left for a substep the independent checker is reviewing.
const CHECK_MINUTES: f64 = 10.0;
/// A quiet spell in a trace longer than this is idle time, not work.
const IDLE_GAP_MINUTES: f64 = 30.0;
/// How far finished substeps' real/planned ratio may scale the plan's estimates.
const SCALE_LIMITS: (f64, f64) = (0.5, 4.0);

/// Where a substep's remaining time came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Agent,
    Plan,
    History,
    Checking,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubstepEta {
    pub substep: String,
    pub title: String,
    pub status: SubstepStatus,
    /// `None` when nothing is known about it yet.
    pub minutes_left: Option<f64>,
    pub basis: Option<Basis>,
    /// The agent's note with its estimate.
    pub note: String,
    /// It has run past its estimate.
    pub overdue: bool,
    /// When it should be done, Unix seconds, waiting for its prerequisites and a free
    /// agent slot included; `None` when that cannot be worked out.
    pub finish_unix: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Eta {
    pub minutes_left: f64,
    /// When the workflow should be done, Unix seconds.
    pub finish_unix: u64,
    /// Unfinished substeps, in workflow order.
    pub substeps: Vec<SubstepEta>,
    /// Substeps with no estimate of any kind, left out of the total.
    pub unknown: usize,
    /// Substeps waiting on the researcher; the ETA assumes an answer comes now.
    pub waiting_on_you: usize,
    /// Real/planned time of finished substeps, applied to the plan's estimates.
    pub plan_scale: f64,
}

/// What a substep's trace says about its timing.
#[derive(Default)]
struct Timing {
    /// Minutes of active work so far, from the agent's first activity; `None` if it never
    /// started. Approval writes a "step entered" event into every substep's trace at
    /// once, so only the agent's own events mark when work began.
    worked: Option<f64>,
    last_ms: Option<u64>,
    /// A compute run has started and not finished: waiting on it is work, not idling.
    in_run: bool,
    /// Minutes left, when it was said, and the note.
    estimate: Option<(f64, u64, String)>,
}

impl Timing {
    /// Active minutes worked by `now_ms`, counting the time since the last event too.
    fn worked_by(&self, now_ms: u64) -> f64 {
        let (Some(worked), Some(last)) = (self.worked, self.last_ms) else {
            return 0.0;
        };
        worked + self.active_gap(minutes_between(last, now_ms))
    }

    /// A quiet spell longer than [`IDLE_GAP_MINUTES`] is the agent stopped or waiting on
    /// the researcher, so only that much of it counts, unless a run is in progress.
    fn active_gap(&self, gap: f64) -> f64 {
        if self.in_run {
            gap
        } else {
            gap.min(IDLE_GAP_MINUTES)
        }
    }
}

fn timing(trace: &[TraceEvent]) -> Timing {
    let mut timing = Timing::default();
    let start = trace
        .iter()
        .position(|event| is_agent_activity(&event.kind));
    for event in start.map_or(&[][..], |start| &trace[start..]) {
        let gap = timing
            .last_ms
            .map_or(0.0, |last| minutes_between(last, event.ts_ms));
        timing.worked = Some(timing.worked.unwrap_or(0.0) + timing.active_gap(gap));
        timing.last_ms = Some(event.ts_ms);
        match &event.kind {
            TraceKind::RunStarted { .. } => timing.in_run = true,
            TraceKind::RunFinished { .. } => timing.in_run = false,
            TraceKind::Estimate { minutes_left, note } => {
                timing.estimate = Some((f64::from(*minutes_left), event.ts_ms, note.clone()));
            }
            _ => {}
        }
    }
    timing
}

fn is_agent_activity(kind: &TraceKind) -> bool {
    matches!(
        kind,
        TraceKind::Message { .. }
            | TraceKind::ToolCall { .. }
            | TraceKind::FileProduced { .. }
            | TraceKind::Question { .. }
            | TraceKind::RunStarted { .. }
            | TraceKind::Estimate { .. }
    )
}

fn minutes_between(from_ms: u64, to_ms: u64) -> f64 {
    to_ms.saturating_sub(from_ms) as f64 / 60_000.0
}

/// How long each finished substep took, and the planned minutes it had.
struct History {
    actual: Vec<f64>,
    scale: f64,
}

fn history(rows: &[(&Substep, SubstepStatus, Timing)]) -> History {
    let mut actual = Vec::new();
    let (mut real_total, mut planned_total) = (0.0, 0.0);
    for (substep, status, timing) in rows {
        let (SubstepStatus::Done, Some(took)) = (status, timing.worked) else {
            continue;
        };
        actual.push(took);
        if let Some(planned) = substep.estimate_minutes {
            real_total += took;
            planned_total += f64::from(planned);
        }
    }
    let scale = if planned_total > 0.0 {
        (real_total / planned_total).clamp(SCALE_LIMITS.0, SCALE_LIMITS.1)
    } else {
        1.0
    };
    actual.sort_by(f64::total_cmp);
    History { actual, scale }
}

fn median(sorted: &[f64]) -> Option<f64> {
    sorted.get(sorted.len() / 2).copied()
}

mod remaining;
pub use remaining::{Planned, eta_of, workflow_eta};
mod revision;
pub use revision::{RevisionEstimate, revision_estimate};

#[cfg(test)]
mod tests;
