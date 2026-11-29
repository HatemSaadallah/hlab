//! The project's hypotheses, read from the tables its plans already write.
//!
//! A study states its hypotheses once, before any run, usually as a Markdown table with an
//! ID column and a hypothesis column, often with "supported if" and "falsified if"
//! columns. Every such table under `research/` is read (run folders and the decision log
//! aside); the first file to define an ID wins. Claims name the hypothesis they are
//! evidence for with `tests:`, and each result.md gives its verdicts by ID.

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hypothesis {
    /// "C4", as the plan names it.
    pub id: String,
    pub statement: String,
    pub supported_if: Option<String>,
    pub falsified_if: Option<String>,
    /// Text after the ID in its cell, like "(descriptive)".
    pub note: Option<String>,
    /// The file it was read from, relative to the project.
    pub source: String,
}

/// Every hypothesis the project's documents define, in the order they appear.
pub fn registry(root: &Path) -> Vec<Hypothesis> {
    let mut files = Vec::new();
    collect_markdown(&root.join("research"), &mut files);
    files.sort();
    let mut found: Vec<Hypothesis> = Vec::new();
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let source = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        for hypothesis in from_markdown(&text, &source) {
            if !found.iter().any(|known| known.id == hypothesis.id) {
                found.push(hypothesis);
            }
        }
    }
    found
}

fn collect_markdown(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "runs" && !name.to_string_lossy().starts_with('.') {
                collect_markdown(&path, files);
            }
        } else if path.extension().is_some_and(|ext| ext == "md") && name != "decision-log.md" {
            files.push(path);
        }
    }
}

/// Which column holds what in a hypothesis table's header.
struct Columns {
    id: usize,
    statement: usize,
    supported: Option<usize>,
    falsified: Option<usize>,
}

impl Columns {
    fn of(header: &[String]) -> Option<Columns> {
        let lower: Vec<String> = header.iter().map(|cell| cell.to_lowercase()).collect();
        let find = |test: &dyn Fn(&str) -> bool| lower.iter().position(|cell| test(cell));
        Some(Columns {
            id: find(&|cell| cell == "id")?,
            statement: find(&|cell| cell.starts_with("hypothes"))?,
            supported: find(&|cell| cell.starts_with("supported")),
            falsified: find(&|cell| cell.starts_with("falsified")),
        })
    }
}

/// The hypotheses in every hypothesis table of one Markdown document.
pub fn from_markdown(text: &str, source: &str) -> Vec<Hypothesis> {
    let mut found = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if !line.trim_start().starts_with('|') {
            continue;
        }
        let Some(columns) = Columns::of(&cells(line)) else {
            continue;
        };
        if !lines.peek().is_some_and(|next| is_separator(next)) {
            continue;
        }
        lines.next();
        while let Some(row) = lines.next_if(|row| row.trim_start().starts_with('|')) {
            if let Some(hypothesis) = hypothesis(&cells(row), &columns, source) {
                found.push(hypothesis);
            }
        }
    }
    found
}

fn hypothesis(row: &[String], columns: &Columns, source: &str) -> Option<Hypothesis> {
    let cell = |index: usize| {
        row.get(index)
            .map(|text| plain(text))
            .filter(|text| !text.is_empty())
    };
    let id_cell = cell(columns.id)?;
    let (id, note) = match id_cell.split_once(char::is_whitespace) {
        Some((id, rest)) => (id.to_string(), Some(rest.trim().to_string())),
        None => (id_cell, None),
    };
    Some(Hypothesis {
        id,
        statement: cell(columns.statement)?,
        supported_if: columns.supported.and_then(cell),
        falsified_if: columns.falsified.and_then(cell),
        note,
        source: source.to_string(),
    })
}

fn is_separator(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// A table row's cells. A `|` inside backticks or escaped as `\|` stays in its cell.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut in_code = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                current.push('|');
                chars.next();
            }
            '`' => {
                in_code = !in_code;
                current.push(c);
            }
            '|' if !in_code => cells.push(std::mem::take(&mut current).trim().to_string()),
            other => current.push(other),
        }
    }
    if !current.trim().is_empty() {
        cells.push(current.trim().to_string());
    }
    cells
}

/// Cell text without Markdown emphasis.
fn plain(text: &str) -> String {
    text.replace("**", "").replace("__", "").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "\
## Hypotheses

| ID | Panel | Hypothesis (paper's claim) | Supported if | Falsified if |
|---|---|---|---|---|
| **T3** | Fig. 2c | The Hebbian term prevents collapse | mean `|z|` in [2.9, 3.9] | any condition fails
| **T4b** (descriptive) | ED 8a | LPL partially loses selectivity | endpoint within 0.15 | no |

Other text.

| ID | Panel | Hypothesis | Supported if | Falsified if |
|---|---|---|---|---|
| **C4** | ED 9a | Decorr. off → dimensional collapse | block-8 PR ≤ 3 | any fails |
";

    #[test]
    fn every_hypothesis_table_in_a_document_is_read() {
        let found = from_markdown(PLAN, "research/plan.md");
        let ids: Vec<&str> = found.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["T3", "T4b", "C4"]);
        assert_eq!(found[2].statement, "Decorr. off → dimensional collapse");
        assert_eq!(found[2].falsified_if.as_deref(), Some("any fails"));
    }

    #[test]
    fn a_pipe_inside_code_stays_in_its_cell_and_a_missing_closing_pipe_is_fine() {
        let found = from_markdown(PLAN, "research/plan.md");
        assert_eq!(
            found[0].supported_if.as_deref(),
            Some("mean `|z|` in [2.9, 3.9]")
        );
        assert_eq!(
            found[0].falsified_if.as_deref(),
            Some("any condition fails")
        );
    }

    #[test]
    fn text_after_the_id_is_kept_as_a_note() {
        let found = from_markdown(PLAN, "research/plan.md");
        assert_eq!(found[1].id, "T4b");
        assert_eq!(found[1].note.as_deref(), Some("(descriptive)"));
    }

    #[test]
    fn tables_without_an_id_and_a_hypothesis_column_are_ignored() {
        let text = "| Run | Condition |\n|---|---|\n| r1 | lpl |\n";
        assert!(from_markdown(text, "x.md").is_empty());
    }

    #[test]
    fn the_registry_reads_research_documents_but_not_runs_or_the_decision_log() {
        let dir = tempfile::tempdir().unwrap();
        let research = dir.path().join("research");
        std::fs::create_dir_all(research.join("experiments/e1/runs/r1")).unwrap();
        std::fs::write(research.join("experiments/plan.md"), PLAN).unwrap();
        let other = "| ID | Hypothesis |\n|---|---|\n| X1 | from a run |\n";
        std::fs::write(research.join("experiments/e1/runs/r1/notes.md"), other).unwrap();
        std::fs::write(research.join("decision-log.md"), other).unwrap();
        let found = registry(dir.path());
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].source, "research/experiments/plan.md");
    }
}
