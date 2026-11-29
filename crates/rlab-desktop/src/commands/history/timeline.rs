//! The Timeline tab and the compact event list under a playbook step.

use std::collections::HashMap;
use std::path::PathBuf;

use rlab_app::workspace::Workspace;
use rlab_core::checker;
use rlab_core::checker::verdict::CheckRecord;
use rlab_core::project::trace::{TraceEvent, TraceKind};
use rlab_core::runs::record::{self, RunRecord};
use rlab_core::types::StepKind;
use serde::Serialize;

use super::events::{Context, Item, StepInfo, present_all};
use super::fold::{EventLine, TimelineFilter, TimelineSection, sections};

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FilterChip {
    pub filter: TimelineFilter,
    pub label: String,
    /// Lines the filter shows.
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TimelineView {
    /// `None` when no card is selected.
    pub card_id: Option<String>,
    pub card_title: String,
    pub filter: TimelineFilter,
    pub filters: Vec<FilterChip>,
    pub sections: Vec<TimelineSection>,
    /// Recorded events, before filtering and folding.
    pub events: u32,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StepEventsView {
    /// The latest key events of the step, newest first.
    pub lines: Vec<EventLine>,
    /// Key events not shown.
    pub more: u32,
    /// Events of the step only the Everything filter shows (file reads, tool use).
    pub hidden: u32,
    /// What to say when there are no key events: "Nothing recorded for this step yet."
    pub empty_note: String,
}

/// Lines the step event list shows.
pub const STEP_EVENT_LINES: usize = 6;

/// What the engine thread hands over; presenting happens off it.
pub struct TraceSnapshot {
    pub root: PathBuf,
    pub card_id: String,
    pub card_title: String,
    pub steps: HashMap<String, StepInfo>,
    pub trace: Vec<TraceEvent>,
}

/// The trace and step titles of a card. The selected card's are already in memory.
pub fn snapshot(workspace: &Workspace, card_id: &str) -> Result<TraceSnapshot, String> {
    let project = workspace
        .project
        .as_ref()
        .ok_or("No Assay project is open")?;
    let card = project
        .card(card_id)
        .ok_or_else(|| format!("There is no card {card_id} in this project"))?;
    let (playbook, trace) = match workspace.view.as_ref().filter(|v| v.card_id == card_id) {
        Some(view) => (view.playbook.clone(), view.trace.clone()),
        None => (
            project.playbook(card).map_err(|err| err.to_string())?,
            project.trace(card_id).map_err(|err| err.to_string())?,
        ),
    };
    let steps = playbook
        .steps
        .iter()
        .map(|step| {
            let info = StepInfo {
                title: step.title.clone(),
                check: step.kind == StepKind::Check,
            };
            (step.id.clone(), info)
        })
        .collect();
    Ok(TraceSnapshot {
        root: workspace.root.clone(),
        card_id: card_id.to_string(),
        card_title: card.meta.title.clone(),
        steps,
        trace,
    })
}

/// Run and check records the trace mentions. They only add detail (a run's kind, a
/// check's findings), so one that cannot be read leaves its event with less.
fn records(snapshot: &TraceSnapshot) -> (HashMap<String, RunRecord>, HashMap<u32, CheckRecord>) {
    let runs = record::list(&snapshot.root, &snapshot.card_id)
        .unwrap_or_default()
        .into_iter()
        .map(|run| (run.run.clone(), run))
        .collect();
    let checks = snapshot
        .trace
        .iter()
        .filter_map(|event| match event.kind {
            TraceKind::Verdict { number, .. } => Some(number),
            _ => None,
        })
        .filter_map(|number| {
            let path = checker::checks_dir(&snapshot.root, &snapshot.card_id)
                .join(format!("{number:03}.json"));
            let text = std::fs::read_to_string(path).ok()?;
            Some((number, serde_json::from_str(&text).ok()?))
        })
        .collect();
    (runs, checks)
}

/// The researcher's names for connections. Like the records, they only add detail: a
/// connections file that cannot be read leaves runs with their bare target keys.
fn target_labels(root: &std::path::Path) -> HashMap<String, String> {
    rlab_core::runs::targets::load_for(root)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(key, target)| Some((key, target.label?)))
        .collect()
}

/// Present the trace once and hand the result to `use_items`.
fn presented<R>(snapshot: &TraceSnapshot, use_items: impl FnOnce(&Context, &[Item]) -> R) -> R {
    let (runs, checks) = records(snapshot);
    let targets = target_labels(&snapshot.root);
    let home = std::env::home_dir();
    let context = Context {
        root: &snapshot.root,
        card_id: &snapshot.card_id,
        home: home.as_deref(),
        steps: &snapshot.steps,
        runs: &runs,
        checks: &checks,
        targets: &targets,
    };
    let items = present_all(&snapshot.trace, &context);
    use_items(&context, &items)
}

/// Sections under every filter, for the chosen one and the counts on the chips.
fn all_sections(snapshot: &TraceSnapshot) -> Vec<(TimelineFilter, Vec<TimelineSection>)> {
    presented(snapshot, |context, items| {
        TimelineFilter::ALL
            .into_iter()
            .map(|filter| (filter, sections(&snapshot.trace, items, filter, context)))
            .collect()
    })
}

fn line_count(sections: &[TimelineSection]) -> u32 {
    sections
        .iter()
        .map(|section| section.lines.len() as u32)
        .sum()
}

pub fn timeline_of(snapshot: &TraceSnapshot, filter: TimelineFilter) -> TimelineView {
    let mut chosen = Vec::new();
    let mut filters = Vec::new();
    for (each, sections) in all_sections(snapshot) {
        filters.push(FilterChip {
            filter: each,
            label: each.label().to_string(),
            count: line_count(&sections),
        });
        if each == filter {
            chosen = sections;
        }
    }
    TimelineView {
        card_id: Some(snapshot.card_id.clone()),
        card_title: snapshot.card_title.clone(),
        filter,
        filters,
        sections: chosen,
        events: snapshot.trace.len() as u32,
    }
}

pub fn no_card(filter: TimelineFilter) -> TimelineView {
    TimelineView {
        card_id: None,
        card_title: String::new(),
        filter,
        filters: Vec::new(),
        sections: Vec::new(),
        events: 0,
    }
}

pub fn step_events_of(snapshot: &TraceSnapshot, step_id: &str) -> StepEventsView {
    let (key, everything) = presented(snapshot, |context, items| {
        let under = |filter| sections(&snapshot.trace, items, filter, context);
        (
            under(TimelineFilter::Key),
            under(TimelineFilter::Everything),
        )
    });
    let of_step = |sections: Vec<TimelineSection>| -> Vec<EventLine> {
        sections
            .into_iter()
            .filter(|section| section.step == step_id)
            .flat_map(|section| section.lines)
            .collect()
    };
    let mut lines = of_step(key);
    let hidden = of_step(everything).len().saturating_sub(lines.len()) as u32;
    let more = lines.len().saturating_sub(STEP_EVENT_LINES) as u32;
    lines.truncate(STEP_EVENT_LINES);
    let empty_note = if hidden > 0 {
        "Only file reads and tool use so far."
    } else {
        "Nothing recorded for this step yet."
    };
    StepEventsView {
        lines,
        more,
        hidden,
        empty_note: empty_note.to_string(),
    }
}
