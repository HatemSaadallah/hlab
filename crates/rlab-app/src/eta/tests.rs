use std::collections::HashMap;
use std::path::Path;

use rlab_core::project::Project;
use rlab_core::project::plan::{self, Proposal, WorkflowManifest};
use rlab_core::project::trace::{self, TraceEvent, TraceKind};
use serde_json::json;

use super::{Basis, workflow_eta};
use crate::graph::SubstepStatus;

const MINUTE_MS: u64 = 60_000;
const NOW_MS: u64 = 1_000 * 60 * MINUTE_MS;

/// An approved workflow whose substeps are `(id, depends_on, planned minutes)`.
fn approved(dir: &Path, substeps: &[(&str, &[&str], Option<u32>)]) -> WorkflowManifest {
    let substeps: Vec<_> = substeps
        .iter()
        .map(|(id, depends_on, minutes)| {
            let mut substep = json!({ "id": id, "title": format!("Do {id}"), "kind": "work", "depends_on": depends_on });
            if let Some(minutes) = minutes {
                substep["estimate_minutes"] = json!(minutes);
            }
            substep
        })
        .collect();
    let proposal: Proposal = serde_json::from_value(json!({
        "title": "Compare learning rates",
        "kind": "experiment",
        "phases": [{ "id": "main", "title": "Main", "substeps": substeps }]
    }))
    .unwrap();
    let planner = plan::start_planning(dir, "Compare learning rates").unwrap();
    let revision = plan::save_draft(dir, &planner.meta.id, &proposal).unwrap();
    plan::approve(dir, &planner.meta.id, &revision).unwrap()
}

fn record(
    dir: &Path,
    manifest: &WorkflowManifest,
    substep: &str,
    minutes_ago: u64,
    kind: TraceKind,
) {
    let project = Project::load(dir).unwrap();
    let task = manifest.task_of(substep).unwrap();
    let event = TraceEvent {
        ts_ms: NOW_MS - minutes_ago * MINUTE_MS,
        card: task.to_string(),
        step: "work".to_string(),
        kind,
    };
    trace::append(&project.trace_path(task), &event).unwrap();
}

fn estimate(minutes_left: u32) -> TraceKind {
    TraceKind::Estimate {
        minutes_left,
        note: String::new(),
    }
}

fn statuses(pairs: &[(&str, SubstepStatus)]) -> HashMap<String, SubstepStatus> {
    pairs
        .iter()
        .map(|(id, status)| (id.to_string(), *status))
        .collect()
}

fn eta(
    dir: &Path,
    manifest: &WorkflowManifest,
    pairs: &[(&str, SubstepStatus)],
    slots: usize,
) -> super::Eta {
    let project = Project::load(dir).unwrap();
    workflow_eta(manifest, &project, &statuses(pairs), slots, NOW_MS)
        .unwrap()
        .unwrap()
}

#[test]
fn an_agents_own_estimate_counts_down_from_when_it_was_given() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path(), &[("a", &[], Some(200))]);
    record(dir.path(), &manifest, "a", 20, estimate(60));
    let eta = eta(dir.path(), &manifest, &[("a", SubstepStatus::Working)], 2);
    assert_eq!(eta.minutes_left.round(), 40.0);
    assert_eq!(eta.substeps[0].basis, Some(Basis::Agent));
    assert_eq!(eta.finish_unix, NOW_MS / 1000 + 40 * 60);
}

#[test]
fn plan_estimates_are_scaled_by_how_long_finished_substeps_really_took() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path(), &[("a", &[], Some(30)), ("b", &["a"], Some(10))]);
    let started = TraceKind::RunStarted {
        run: "r1".to_string(),
        target: "local".to_string(),
    };
    record(dir.path(), &manifest, "a", 100, started);
    record(dir.path(), &manifest, "a", 40, TraceKind::StepDone);
    let eta = eta(
        dir.path(),
        &manifest,
        &[("a", SubstepStatus::Done), ("b", SubstepStatus::Ready)],
        2,
    );
    assert_eq!(eta.plan_scale, 2.0);
    assert_eq!(eta.minutes_left, 20.0);
    assert_eq!(eta.substeps.len(), 1);
}

#[test]
fn the_session_limit_and_dependencies_shape_the_finish_time() {
    let dir = tempfile::tempdir().unwrap();
    let substeps: &[(&str, &[&str], Option<u32>)] = &[
        ("a", &[], Some(30)),
        ("b", &[], Some(20)),
        ("c", &["a"], Some(10)),
    ];
    let manifest = approved(dir.path(), substeps);
    let pairs = [
        ("a", SubstepStatus::Working),
        ("b", SubstepStatus::Queued),
        ("c", SubstepStatus::Waiting),
    ];
    // One slot: a, then the longer b, then c.
    assert_eq!(eta(dir.path(), &manifest, &pairs, 1).minutes_left, 60.0);
    // Two slots: b runs beside a, and c follows a.
    assert_eq!(eta(dir.path(), &manifest, &pairs, 2).minutes_left, 40.0);
}

#[test]
fn each_substep_says_when_it_should_be_done() {
    let dir = tempfile::tempdir().unwrap();
    let substeps: &[(&str, &[&str], Option<u32>)] = &[
        ("a", &[], Some(30)),
        ("b", &[], Some(20)),
        ("c", &["a"], Some(10)),
        ("d", &[], None),
    ];
    let manifest = approved(dir.path(), substeps);
    let pairs = [
        ("a", SubstepStatus::Working),
        ("b", SubstepStatus::Queued),
        ("c", SubstepStatus::Waiting),
        ("d", SubstepStatus::Waiting),
    ];
    let result = eta(dir.path(), &manifest, &pairs, 2);
    let start = result.finish_unix - 40 * 60;
    let finish = |id: &str| {
        let row = result
            .substeps
            .iter()
            .find(|row| row.substep == id)
            .unwrap();
        row.finish_unix.map(|unix| (unix - start) / 60)
    };
    // c has 10 minutes of work but waits 30 for a first.
    assert_eq!(
        (finish("a"), finish("b"), finish("c")),
        (Some(30), Some(20), Some(40))
    );
    // Nothing is known about d, so neither is when it finishes.
    assert_eq!(finish("d"), None);
}

#[test]
fn a_substep_past_its_estimate_is_overdue_but_still_needs_time() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path(), &[("a", &[], None)]);
    record(dir.path(), &manifest, "a", 30, estimate(10));
    let eta = eta(dir.path(), &manifest, &[("a", SubstepStatus::Working)], 1);
    assert!(eta.substeps[0].overdue);
    assert!(eta.minutes_left > 0.0);
}

#[test]
fn substeps_with_no_estimate_of_any_kind_are_counted_not_guessed() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path(), &[("a", &[], Some(15)), ("b", &[], None)]);
    let pairs = [("a", SubstepStatus::Ready), ("b", SubstepStatus::Ready)];
    let eta = eta(dir.path(), &manifest, &pairs, 2);
    assert_eq!(eta.unknown, 1);
    assert_eq!(eta.minutes_left, 15.0);
}

#[test]
fn a_finished_workflow_has_no_eta() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path(), &[("a", &[], Some(15))]);
    let project = Project::load(dir.path()).unwrap();
    let done = statuses(&[("a", SubstepStatus::Done)]);
    assert_eq!(
        workflow_eta(&manifest, &project, &done, 1, NOW_MS).unwrap(),
        None
    );
}

fn message() -> TraceKind {
    TraceKind::Message {
        session: String::new(),
        uuid: String::new(),
        role: rlab_core::project::trace::Role::Agent,
        summary: "working".to_string(),
        text: None,
    }
}

#[test]
fn a_long_quiet_spell_counts_as_idle_time_not_work() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = approved(dir.path(), &[("a", &[], None), ("b", &[], None)]);
    // Twenty minutes of work, then the agent sat waiting overnight before it was checked.
    record(dir.path(), &manifest, "a", 1000, message());
    record(dir.path(), &manifest, "a", 980, message());
    record(dir.path(), &manifest, "a", 200, TraceKind::StepDone);
    let pairs = [("a", SubstepStatus::Done), ("b", SubstepStatus::Ready)];
    let eta = eta(dir.path(), &manifest, &pairs, 1);
    assert_eq!(eta.substeps[0].basis, Some(Basis::History));
    assert_eq!(eta.minutes_left, 50.0);
}
