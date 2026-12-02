//! Each unfinished substep's remaining time, and the workflow's ETA from them.

use std::collections::{BTreeMap, HashMap, HashSet};

use hlab_core::project::Project;
use hlab_core::project::plan::{Proposal, Substep, WorkflowManifest};

use super::schedule::{self, Item};
use super::{
    Basis, CHECK_MINUTES, Eta, History, MIN_MINUTES_LEFT, SubstepEta, Timing, history, median,
    minutes_between, timing,
};
use crate::graph::SubstepStatus;

/// The workflow's ETA at `now_ms`, or `None` once nothing is left to do. `slots` is the
/// number of agents that may run at once.
pub fn workflow_eta(
    manifest: &WorkflowManifest,
    project: &Project,
    statuses: &HashMap<String, SubstepStatus>,
    slots: usize,
    now_ms: u64,
) -> hlab_core::Result<Option<Eta>> {
    let plan = Planned {
        proposal: &manifest.proposal,
        tasks: &manifest.tasks,
        statuses,
        fresh: &HashSet::new(),
    };
    eta_of(&plan, project, slots, now_ms)
}

/// A workflow to estimate: its substeps, their tasks and statuses, and the substeps that
/// start over from nothing (redone, new or out of date after a revision).
pub struct Planned<'a> {
    pub proposal: &'a Proposal,
    pub tasks: &'a BTreeMap<String, String>,
    pub statuses: &'a HashMap<String, SubstepStatus>,
    pub fresh: &'a HashSet<String>,
}

/// The ETA of `plan` at `now_ms`, or `None` once nothing is left to do.
pub fn eta_of(
    plan: &Planned,
    project: &Project,
    slots: usize,
    now_ms: u64,
) -> hlab_core::Result<Option<Eta>> {
    let mut rows = Vec::new();
    for (_, substep) in plan.proposal.substeps() {
        // Work that starts over has no time on it yet, whatever its trace says.
        if plan.fresh.contains(&substep.id) {
            rows.push((substep, SubstepStatus::Waiting, Timing::default()));
            continue;
        }
        let task = plan.tasks.get(&substep.id);
        let (Some(task), Some(status)) = (task, plan.statuses.get(&substep.id)) else {
            continue;
        };
        rows.push((substep, *status, timing(&project.trace(task)?)));
    }
    let history = history(&rows);
    let unfinished: Vec<SubstepEta> = rows
        .iter()
        .filter(|(_, status, _)| !finished(*status))
        .map(|(substep, status, timing)| substep_eta(substep, *status, timing, &history, now_ms))
        .collect();
    if unfinished.is_empty() {
        return Ok(None);
    }
    let items: Vec<Item> = rows
        .iter()
        .map(|(substep, status, _)| schedule_item(substep, *status, &unfinished))
        .collect();
    let finishes = schedule::finish_times(&items, slots);
    let minutes_left = finishes.values().copied().fold(0.0, f64::max);
    let at = |minutes: f64| now_ms / 1000 + (minutes * 60.0).round() as u64;
    let finish_unix = at(minutes_left);
    let mut unfinished = unfinished;
    for eta in &mut unfinished {
        // A substep with no estimate takes no time in the schedule, so its "finish"
        // would only say when its prerequisites are done: leave it unknown.
        if eta.minutes_left.is_some() {
            eta.finish_unix = finishes.get(&eta.substep).map(|minutes| at(*minutes));
        }
    }
    Ok(Some(Eta {
        minutes_left,
        finish_unix,
        unknown: unfinished
            .iter()
            .filter(|eta| eta.minutes_left.is_none())
            .count(),
        waiting_on_you: unfinished
            .iter()
            .filter(|eta| waits_on_researcher(eta.status))
            .count(),
        plan_scale: history.scale,
        substeps: unfinished,
    }))
}

fn finished(status: SubstepStatus) -> bool {
    matches!(status, SubstepStatus::Done | SubstepStatus::Abandoned)
}

fn waits_on_researcher(status: SubstepStatus) -> bool {
    matches!(
        status,
        SubstepStatus::NeedsYou | SubstepStatus::Paused | SubstepStatus::Blocked
    )
}

/// Has an agent (or the checker) on it, so it holds a session slot now.
fn holds_slot(status: SubstepStatus) -> bool {
    matches!(
        status,
        SubstepStatus::Working
            | SubstepStatus::RunGoing
            | SubstepStatus::PlanReview
            | SubstepStatus::NeedsYou
            | SubstepStatus::Paused
            | SubstepStatus::Checking
            | SubstepStatus::Blocked
    )
}

fn schedule_item(substep: &Substep, status: SubstepStatus, unfinished: &[SubstepEta]) -> Item {
    let minutes_left = unfinished
        .iter()
        .find(|eta| eta.substep == substep.id)
        .and_then(|eta| eta.minutes_left);
    Item {
        id: substep.id.clone(),
        depends_on: substep.depends_on.clone(),
        minutes_left,
        done: finished(status),
        started: holds_slot(status),
    }
}

fn substep_eta(
    substep: &Substep,
    status: SubstepStatus,
    timing: &Timing,
    history: &History,
    now_ms: u64,
) -> SubstepEta {
    let mut eta = SubstepEta {
        substep: substep.id.clone(),
        title: substep.title.clone(),
        status,
        minutes_left: None,
        basis: None,
        note: String::new(),
        overdue: false,
        finish_unix: None,
    };
    if status == SubstepStatus::Checking {
        eta.minutes_left = Some(CHECK_MINUTES);
        eta.basis = Some(Basis::Checking);
        return eta;
    }
    let (left, basis) = match &timing.estimate {
        Some((minutes, said_at, note)) => {
            eta.note = note.clone();
            (*minutes - minutes_between(*said_at, now_ms), Basis::Agent)
        }
        None => {
            let Some((total, basis)) = planned_total(substep, history) else {
                return eta;
            };
            (total - timing.worked_by(now_ms), basis)
        }
    };
    eta.overdue = left < MIN_MINUTES_LEFT && timing.worked.is_some();
    eta.minutes_left = Some(left.max(MIN_MINUTES_LEFT));
    eta.basis = Some(basis);
    eta
}

/// The whole substep's expected minutes when its agent has not said: the plan, scaled
/// by how finished substeps compared with theirs, else the median finished substep.
fn planned_total(substep: &Substep, history: &History) -> Option<(f64, Basis)> {
    match substep.estimate_minutes {
        Some(planned) => Some((f64::from(planned) * history.scale, Basis::Plan)),
        None => median(&history.actual).map(|minutes| (minutes, Basis::History)),
    }
}
