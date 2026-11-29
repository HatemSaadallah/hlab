//! From presented events to what the Timeline draws: filtered, with bursts of file writes
//! and commands folded into one line, grouped under the step they happened in.

use std::collections::BTreeMap;

use rlab_core::project::trace::TraceEvent;
use serde::{Deserialize, Serialize};

use super::events::{Class, Context, EventFact, EventKind, EventTone, Item};
use super::text::{count, file_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum TimelineFilter {
    /// Milestones, messages and folded summaries of commands and files.
    Key,
    Messages,
    Commands,
    Files,
    Everything,
}

impl TimelineFilter {
    pub const ALL: [TimelineFilter; 5] = [
        TimelineFilter::Key,
        TimelineFilter::Messages,
        TimelineFilter::Commands,
        TimelineFilter::Files,
        TimelineFilter::Everything,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TimelineFilter::Key => "Key events",
            TimelineFilter::Messages => "Messages",
            TimelineFilter::Commands => "Commands",
            TimelineFilter::Files => "Files",
            TimelineFilter::Everything => "Everything",
        }
    }

    pub fn keeps(self, class: Class) -> bool {
        match self {
            TimelineFilter::Key => !matches!(class, Class::FileRead | Class::Other),
            TimelineFilter::Messages => matches!(class, Class::Conversation | Class::Question),
            TimelineFilter::Commands => class == Class::Command,
            TimelineFilter::Files => matches!(class, Class::FileWrite | Class::FileRead),
            TimelineFilter::Everything => true,
        }
    }

    /// A filter about one kind of thing lists each one; the others fold bursts.
    fn folds(self) -> bool {
        matches!(self, TimelineFilter::Key | TimelineFilter::Everything)
    }
}

/// One file or command inside a folded burst.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BurstItem {
    pub text: String,
    pub at: f64,
    pub hint: Option<String>,
    /// The file, as an absolute path, when it is on this computer.
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EventLine {
    /// Stable across refreshes: the first trace event the line stands for.
    pub id: String,
    pub kind: EventKind,
    pub tone: EventTone,
    pub title: String,
    pub detail: Option<String>,
    pub detail_mono: bool,
    /// When it happened (the last item, for a burst).
    pub at: f64,
    /// When a burst began.
    pub from: Option<f64>,
    /// The files or commands of a folded burst, oldest first; empty otherwise.
    pub items: Vec<BurstItem>,
    pub facts: Vec<EventFact>,
    /// The one file the line is about, as an absolute path, when it is on this computer.
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TimelineSection {
    pub id: String,
    pub step: String,
    pub title: String,
    /// 2 for the second time the card went through this step, and so on.
    pub round: u32,
    pub from: f64,
    pub to: f64,
    /// Newest first.
    pub lines: Vec<EventLine>,
}

/// A stretch of the trace spent in one step.
struct Stretch {
    step: String,
    first: usize,
    last: usize,
}

fn stretches(trace: &[TraceEvent]) -> Vec<Stretch> {
    let mut stretches: Vec<Stretch> = Vec::new();
    for (index, event) in trace.iter().enumerate() {
        match stretches.last_mut() {
            Some(open) if open.step == event.step => open.last = index,
            _ => stretches.push(Stretch {
                step: event.step.clone(),
                first: index,
                last: index,
            }),
        }
    }
    stretches
}

/// Sections newest first, each with its lines newest first. Sections with nothing to show
/// under `filter` are left out.
pub fn sections(
    trace: &[TraceEvent],
    items: &[Item],
    filter: TimelineFilter,
    context: &Context,
) -> Vec<TimelineSection> {
    let mut rounds: BTreeMap<&str, u32> = BTreeMap::new();
    let mut sections = Vec::new();
    for stretch in stretches(trace) {
        let round = rounds.entry(&trace[stretch.first].step).or_insert(0);
        *round += 1;
        let kept: Vec<&Item> = items
            .iter()
            .filter(|item| (stretch.first..=stretch.last).contains(&item.index))
            .filter(|item| filter.keeps(item.class))
            .collect();
        let mut lines = fold(&kept, filter.folds());
        if lines.is_empty() {
            continue;
        }
        lines.reverse();
        sections.push(TimelineSection {
            id: format!("s{}", stretch.first),
            title: context.step_title(&stretch.step),
            step: stretch.step,
            round: *round,
            from: trace[stretch.first].ts_ms as f64 / 1000.0,
            to: trace[stretch.last].ts_ms as f64 / 1000.0,
            lines,
        });
    }
    sections.reverse();
    sections
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Burst {
    Files,
    Commands,
    Reads,
}

fn burst_of(class: Class) -> Option<Burst> {
    match class {
        Class::FileWrite => Some(Burst::Files),
        Class::Command => Some(Burst::Commands),
        Class::FileRead => Some(Burst::Reads),
        Class::Milestone | Class::Conversation | Class::Question | Class::Other => None,
    }
}

/// Oldest first in, oldest first out.
fn fold(items: &[&Item], folds: bool) -> Vec<EventLine> {
    let mut lines = Vec::new();
    let mut run: Vec<&Item> = Vec::new();
    for item in items {
        let burst = burst_of(item.class).filter(|_| folds);
        let same = run.first().and_then(|first| burst_of(first.class)) == burst;
        if !(burst.is_some() && same) {
            flush(&mut run, &mut lines);
        }
        match burst {
            Some(_) => run.push(item),
            None => lines.push(line(item)),
        }
    }
    flush(&mut run, &mut lines);
    lines
}

fn flush(run: &mut Vec<&Item>, lines: &mut Vec<EventLine>) {
    if let Some(folded) = burst_line(run) {
        lines.push(folded);
    }
    run.clear();
}

fn line(item: &Item) -> EventLine {
    EventLine {
        id: format!("e{}", item.index),
        kind: item.kind,
        tone: item.tone,
        title: item.title.clone(),
        detail: item.detail.clone(),
        detail_mono: item.detail_mono,
        at: item.at,
        from: None,
        items: Vec::new(),
        facts: item.facts.clone(),
        file: item.file.clone(),
    }
}

/// Files written twice in a burst appear once, with their latest hash.
fn unique_entries(run: &[&Item]) -> Vec<BurstItem> {
    let mut entries: Vec<BurstItem> = Vec::new();
    for item in run {
        let text = item.entry.clone().unwrap_or_else(|| item.title.clone());
        entries.retain(|entry| entry.text != text);
        entries.push(BurstItem {
            text,
            at: item.at,
            hint: item.entry_hint.clone(),
            file: item.file.clone(),
        });
    }
    entries
}

fn burst_line(run: &[&Item]) -> Option<EventLine> {
    let (first, last) = (run.first()?, run.last()?);
    let burst = burst_of(first.class)?;
    let items = match burst {
        Burst::Commands => run
            .iter()
            .map(|item| BurstItem {
                text: item.entry.clone().unwrap_or_default(),
                at: item.at,
                hint: None,
                file: None,
            })
            .collect(),
        Burst::Files | Burst::Reads => unique_entries(run),
    };
    if items.len() == 1 {
        return Some(line(last));
    }
    let (verb, one, many) = match burst {
        Burst::Files => ("Wrote", "file", "files"),
        Burst::Commands => ("Ran", "command", "commands"),
        Burst::Reads => ("Read", "file", "files"),
    };
    let names: Vec<&str> = items.iter().map(|item| file_name(&item.text)).collect();
    let detail = match burst {
        Burst::Commands => None,
        Burst::Files | Burst::Reads => Some(super::text::truncate(&names.join(", "), 120)),
    };
    Some(EventLine {
        id: format!("e{}", first.index),
        kind: first.kind,
        tone: EventTone::Neutral,
        title: format!("{verb} {}", count(items.len(), one, many)),
        detail,
        detail_mono: false,
        at: last.at,
        from: Some(first.at),
        items,
        facts: Vec::new(),
        file: None,
    })
}

#[cfg(test)]
#[path = "fold_tests.rs"]
mod tests;
