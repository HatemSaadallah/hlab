//! The Decision log tab: `research/decision-log.md` by day, newest first, with who
//! decided, about which card, and why.

use std::collections::HashMap;
use std::path::Path;

use rlab_app::decision_log::{self, LogEntry, LogFilter};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum DecisionFilter {
    Everything,
    Decisions,
    YourChoices,
    Checks,
}

impl DecisionFilter {
    const ALL: [DecisionFilter; 4] = [
        DecisionFilter::Everything,
        DecisionFilter::Decisions,
        DecisionFilter::YourChoices,
        DecisionFilter::Checks,
    ];

    fn rule(self) -> LogFilter {
        match self {
            DecisionFilter::Everything => LogFilter::Everything,
            DecisionFilter::Decisions => LogFilter::Decisions,
            DecisionFilter::YourChoices => LogFilter::YourChoices,
            DecisionFilter::Checks => LogFilter::Checks,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum LogAuthor {
    You,
    Lead,
    Agent,
    Rlab,
}

fn author(name: &str) -> LogAuthor {
    match name {
        "researcher" => LogAuthor::You,
        "lead" => LogAuthor::Lead,
        "agent" => LogAuthor::Agent,
        _ => LogAuthor::Rlab,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DecisionEntry {
    pub id: String,
    /// "18:49", as written in the log.
    pub time: String,
    pub author: LogAuthor,
    pub task: Option<String>,
    pub task_title: Option<String>,
    pub what: String,
    pub why: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DecisionDay {
    /// Unique in the view: the same date can head two groups when a merged or edited log
    /// repeats it further down.
    pub id: String,
    /// "2026-11-27", as written in the log.
    pub day: String,
    pub entries: Vec<DecisionEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DecisionChip {
    pub filter: DecisionFilter,
    pub label: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DecisionLogView {
    /// Relative to the project.
    pub path: String,
    pub exists: bool,
    pub filter: DecisionFilter,
    pub filters: Vec<DecisionChip>,
    /// Newest day first, newest entry first.
    pub days: Vec<DecisionDay>,
    pub shown: u32,
    pub total: u32,
}

fn matches(entry: &LogEntry, title: Option<&String>, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let fields = [
        Some(&entry.what),
        entry.why.as_ref(),
        entry.task.as_ref(),
        title,
    ];
    fields
        .into_iter()
        .flatten()
        .any(|field| field.to_lowercase().contains(query))
}

/// Entries under `filter` whose text has `query` in it, by day.
pub fn log_of(
    root: &Path,
    titles: &HashMap<String, String>,
    filter: DecisionFilter,
    query: &str,
) -> Result<DecisionLogView, String> {
    let path = rlab_core::project::decisions::path(root);
    let entries = decision_log::read(root).map_err(|err| err.to_string())?;
    let query = query.trim().to_lowercase();
    let title_of = |entry: &LogEntry| entry.task.as_ref().and_then(|task| titles.get(task));
    let searched: Vec<(usize, &LogEntry)> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| matches(entry, title_of(entry), &query))
        .collect();
    let filters = DecisionFilter::ALL
        .into_iter()
        .map(|each| DecisionChip {
            filter: each,
            label: each.rule().label().to_string(),
            count: searched
                .iter()
                .filter(|(_, e)| each.rule().keeps(e))
                .count() as u32,
        })
        .collect();
    let mut days: Vec<DecisionDay> = Vec::new();
    let mut shown = 0;
    for (index, entry) in searched.iter().filter(|(_, e)| filter.rule().keeps(e)) {
        shown += 1;
        let row = DecisionEntry {
            id: format!("d{}", entries.len() - index),
            time: entry.time.clone(),
            author: author(&entry.author),
            task: entry.task.clone(),
            task_title: title_of(entry).cloned(),
            what: entry.what.clone(),
            why: entry.why.clone(),
        };
        match days.last_mut().filter(|day| day.day == entry.day) {
            Some(day) => day.entries.push(row),
            None => days.push(DecisionDay {
                id: format!("day-{}", days.len()),
                day: entry.day.clone(),
                entries: vec![row],
            }),
        }
    }
    Ok(DecisionLogView {
        path: path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string(),
        exists: path.exists(),
        filter,
        filters,
        days,
        shown,
        total: entries.len() as u32,
    })
}
