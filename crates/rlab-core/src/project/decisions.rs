//! The project's decision log, `research/decision-log.md`: a dated, human-readable record
//! of everything that shapes the work. Assay appends to it on its own (plans, substeps,
//! gates, checks, the researcher's answers, the lead's actions), and agents add their
//! own decisions with the `record_decision` tool. It is committed with the project.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

const HEADER: &str = "# Decision log\n\nEverything that shaped this project, newest at the bottom. Assay writes the \
dated entries as the work happens; agents add the decisions they make and why.\n";

/// Who an entry comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    /// Assay itself, recording an event.
    Rlab,
    /// The researcher (an answer, an approval).
    Researcher,
    /// The project lead agent.
    Lead,
    /// The agent working on a task.
    Agent,
}

impl Author {
    fn label(self) -> &'static str {
        match self {
            Author::Rlab => "rlab",
            Author::Researcher => "researcher",
            Author::Lead => "lead",
            Author::Agent => "agent",
        }
    }
}

/// One entry: what happened, about which task (if any), and optionally why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry<'a> {
    pub author: Author,
    pub task: Option<&'a str>,
    pub what: &'a str,
    pub why: Option<&'a str>,
}

pub fn path(root: &Path) -> PathBuf {
    root.join("research/decision-log.md")
}

/// Create the log with its header if the project has none.
pub fn ensure(root: &Path) -> Result<()> {
    let path = path(root);
    if path.exists() {
        return Ok(());
    }
    crate::util::fs::create_new(&path, HEADER).map(|_| ())
}

/// Append `entry`, under a heading for today's date when it is the first entry of the day.
pub fn record(root: &Path, entry: &Entry) -> Result<()> {
    ensure(root)?;
    let path = path(root);
    let now = chrono::Local::now();
    let day = now.format("%Y-%m-%d").to_string();
    let existing = std::fs::read_to_string(&path).map_err(Error::io(&path))?;
    let mut text = String::new();
    if !existing.contains(&format!("\n## {day}\n")) {
        text.push_str(&format!("\n## {day}\n\n"));
    }
    text.push_str(&format_entry(&now.format("%H:%M").to_string(), entry));
    let mut file = OpenOptions::new()
        .append(true)
        .open(&path)
        .map_err(Error::io(&path))?;
    file.write_all(text.as_bytes()).map_err(Error::io(&path))
}

/// The text that recording `entries` now would add to the log, header and day heading
/// included, for a caller that writes it as part of a larger change it can undo.
pub fn pending_text(root: &Path, entries: &[Entry]) -> Result<String> {
    let path = path(root);
    let existing = crate::util::fs::read_optional(&path)?;
    let now = chrono::Local::now();
    let day = now.format("%Y-%m-%d").to_string();
    let mut text = String::new();
    if existing.is_none() {
        text.push_str(HEADER);
    }
    let has_day = existing.is_some_and(|log| log.contains(&format!("\n## {day}\n")));
    if !has_day {
        text.push_str(&format!("\n## {day}\n\n"));
    }
    let time = now.format("%H:%M").to_string();
    for entry in entries {
        text.push_str(&format_entry(&time, entry));
    }
    Ok(text)
}

/// Record an event Assay observed about `task`.
pub fn event(root: &Path, task: Option<&str>, what: &str) -> Result<()> {
    record(
        root,
        &Entry {
            author: Author::Rlab,
            task,
            what,
            why: None,
        },
    )
}

/// Record something the researcher decided.
pub fn by_researcher(root: &Path, task: Option<&str>, what: &str) -> Result<()> {
    record(
        root,
        &Entry {
            author: Author::Researcher,
            task,
            what,
            why: None,
        },
    )
}

fn format_entry(time: &str, entry: &Entry) -> String {
    let what = one_line(entry.what);
    let task = entry
        .task
        .map(|task| format!(" `{task}`"))
        .unwrap_or_default();
    let mut line = format!("- {time} · {}{task}: {what}", entry.author.label());
    if let Some(why) = entry.why.filter(|why| !why.trim().is_empty()) {
        line.push_str(&format!(" — because {}", one_line(why)));
    }
    line.push('\n');
    line
}

/// Keep each entry on one Markdown list line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_land_under_one_heading_per_day() {
        let dir = tempfile::tempdir().unwrap();
        let entry = Entry {
            author: Author::Rlab,
            task: Some("e0001"),
            what: "Workflow approved",
            why: None,
        };
        record(dir.path(), &entry).unwrap();
        record(dir.path(), &entry).unwrap();
        let text = std::fs::read_to_string(path(dir.path())).unwrap();
        assert!(text.starts_with("# Decision log"));
        assert_eq!(text.matches("\n## ").count(), 1);
        assert_eq!(text.matches("rlab `e0001`: Workflow approved").count(), 2);
    }

    #[test]
    fn reasons_and_multiline_text_stay_on_one_line() {
        let line = format_entry(
            "10:00",
            &Entry {
                author: Author::Agent,
                task: None,
                what: "Use a 45k/5k\nsplit",
                why: Some("the paper\nholds out 10%"),
            },
        );
        assert_eq!(
            line,
            "- 10:00 · agent: Use a 45k/5k split — because the paper holds out 10%\n"
        );
    }
}
