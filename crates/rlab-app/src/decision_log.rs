//! Reading the project's decision log (`research/decision-log.md`) back into entries
//! for the studio's Decision log tab, newest first.

use std::path::Path;

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub day: String,
    pub time: String,
    pub author: String,
    pub task: Option<String>,
    pub what: String,
    pub why: Option<String>,
}

/// Which entries the tab shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFilter {
    #[default]
    Everything,
    /// Decisions agents and the lead made, with their reasons.
    Decisions,
    /// What the researcher asked, answered or approved.
    YourChoices,
    /// Gates, checker verdicts and finished steps.
    Checks,
}

impl LogFilter {
    pub const ALL: [LogFilter; 4] = [
        LogFilter::Everything,
        LogFilter::Decisions,
        LogFilter::YourChoices,
        LogFilter::Checks,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LogFilter::Everything => "Everything",
            LogFilter::Decisions => "Decisions",
            LogFilter::YourChoices => "Your choices",
            LogFilter::Checks => "Checks",
        }
    }

    pub fn keeps(self, entry: &LogEntry) -> bool {
        match self {
            LogFilter::Everything => true,
            LogFilter::Decisions => matches!(entry.author.as_str(), "agent" | "lead"),
            LogFilter::YourChoices => entry.author == "researcher",
            LogFilter::Checks => entry.author == "rlab",
        }
    }
}

/// Every entry in the log, newest first. A missing log has none.
pub fn read(root: &Path) -> rlab_core::Result<Vec<LogEntry>> {
    let path = rlab_core::project::decisions::path(root);
    let text = rlab_core::util::fs::read_optional(&path)?.unwrap_or_default();
    let mut entries = parse(&text);
    entries.reverse();
    Ok(entries)
}

/// Parse the log's `## <day>` headings and `- HH:MM · author \`task\`: what — because why`
/// lines; anything else (the header, hand edits) is skipped.
pub fn parse(text: &str) -> Vec<LogEntry> {
    let mut day = String::new();
    let mut entries = Vec::new();
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            day = heading.trim().to_string();
        } else if let Some(entry) = line
            .strip_prefix("- ")
            .and_then(|rest| parse_entry(&day, rest))
        {
            entries.push(entry);
        }
    }
    entries
}

fn parse_entry(day: &str, line: &str) -> Option<LogEntry> {
    let (time, rest) = line.split_once(" · ")?;
    let (head, body) = rest.split_once(": ")?;
    let (author, task) = match head.split_once(" `") {
        Some((author, task)) => (author, Some(task.trim_end_matches('`').to_string())),
        None => (head, None),
    };
    let (what, why) = match body.split_once(" — because ") {
        Some((what, why)) => (what, Some(why.to_string())),
        None => (body, None),
    };
    Some(LogEntry {
        day: day.to_string(),
        time: time.trim().to_string(),
        author: author.trim().to_string(),
        task,
        what: what.to_string(),
        why,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Decision log\n\nIntro text.\n\n## 2026-11-27\n\n- 18:49 · researcher: Approved the workflow “X”\n- 19:31 · agent `r0002-read`: Fit the probe on the 20% split — because the official code uses val_split=0.2\n";

    #[test]
    fn entries_are_parsed_with_task_and_reason() {
        let entries = parse(LOG);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].author, "agent");
        assert_eq!(entries[1].task.as_deref(), Some("r0002-read"));
        assert_eq!(
            entries[1].why.as_deref(),
            Some("the official code uses val_split=0.2")
        );
        assert_eq!(entries[0].day, "2026-11-27");
    }

    #[test]
    fn filters_split_by_author() {
        let entries = parse(LOG);
        assert!(LogFilter::YourChoices.keeps(&entries[0]));
        assert!(!LogFilter::YourChoices.keeps(&entries[1]));
        assert!(LogFilter::Decisions.keeps(&entries[1]));
    }
}
