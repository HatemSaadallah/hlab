//! A run starting and ending, as timeline events: which kind of run, on the connection's
//! own name ("Nour's HPC"), and how it ended in words.

use rlab_core::runs::record::RunRecord;
use rlab_core::types::RunKind;

use super::events::{Class, Context, EventFact, EventKind, EventTone, Item};
use super::text::minutes;

pub fn run_kind_word(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Smoke => "smoke",
        RunKind::Full => "full",
    }
}

fn run_kind_title(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Smoke => "Smoke run",
        RunKind::Full => "Full run",
    }
}

/// "Full run r4", or "Run r4" when the run's record is missing.
fn run_name(run: &str, record: Option<&RunRecord>) -> String {
    match record {
        Some(record) => format!("{} {run}", run_kind_title(record.kind)),
        None => format!("Run {run}"),
    }
}

/// The connection's own name when it has one, else its key.
fn target_name<'a>(target: &'a str, context: &'a Context) -> &'a str {
    context.targets.get(target).map_or(target, String::as_str)
}

fn target_fact(target: &str, context: &Context) -> EventFact {
    match context.targets.get(target) {
        Some(label) => EventFact::text("Target", format!("{label} · {target}")),
        None => EventFact::text("Target", target),
    }
}

pub fn run_started(run: &str, target: &str, context: &Context) -> Item {
    let record = context.runs.get(run);
    let where_ = target_name(target, context);
    let title = match record {
        Some(record) => format!(
            "Started {} run {run} on {where_}",
            run_kind_word(record.kind)
        ),
        None => format!("Started run {run} on {where_}"),
    };
    let mut facts = vec![target_fact(target, context)];
    let mut item = Item::new(Class::Milestone, EventKind::Run, EventTone::Accent, title);
    if let Some(job) = record.and_then(|record| record.job_id.as_deref()) {
        item = item.detail(format!("Slurm job {job}"));
        facts.push(EventFact::mono("Slurm job", job));
    }
    if let Some(dir) = record.and_then(|record| record.remote_dir.as_deref()) {
        facts.push(EventFact::mono("Remote folder", dir));
    }
    item.facts(facts)
}

pub fn run_finished(run: &str, exit_code: i32, ended_ms: u64, context: &Context) -> Item {
    let record = context.runs.get(run);
    let name = run_name(run, record);
    let took = record
        .map(|record| ended_ms.saturating_sub(record.started_ms) / 60_000)
        .map(|spent| format!(" after {}", minutes(spent as u32)))
        .unwrap_or_default();
    let (tone, title, state) = if exit_code == 0 {
        (
            EventTone::Success,
            format!("{name} succeeded{took}"),
            "Succeeded".to_string(),
        )
    } else {
        (
            EventTone::Danger,
            format!("{name} failed (exit code {exit_code}){took}"),
            format!("Failed with exit code {exit_code}"),
        )
    };
    let mut item = Item::new(Class::Milestone, EventKind::Run, tone, title);
    let mut facts = Vec::new();
    if let Some(record) = record {
        item = item.detail(format!("on {}", target_name(&record.target, context)));
        facts.push(target_fact(&record.target, context));
        if let Some(job) = record.job_id.as_deref() {
            facts.push(EventFact::mono("Slurm job", job));
        }
    }
    facts.push(EventFact::text("State", state));
    item.facts(facts)
}
