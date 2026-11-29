//! One file's changes as lines the screen colours: hunks, additions, removals and context,
//! each with its line numbers, plus a note instead when the file cannot be shown.

use std::path::Path;

use rlab_core::git::{self, FileChange};
use serde::Serialize;

/// Untracked files larger than this are not read into the window.
const LARGEST_SHOWN: u64 = 512 * 1024;
/// Diffs longer than this are cut, so a regenerated data file does not freeze the screen.
const MOST_LINES: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum DiffLineKind {
    /// `@@ -12,4 +12,6 @@ def train():`
    Hunk,
    Added,
    Removed,
    Context,
    /// "Staged" / "Not staged yet" when a file has both.
    Section,
    /// `\ No newline at end of file`, "Binary files differ", a mode change.
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub text: String,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum DiffNotice {
    Binary,
    TooLarge { bytes: f64 },
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DiffView {
    pub path: String,
    pub lines: Vec<DiffLine>,
    pub added: u32,
    pub removed: u32,
    /// Lines left out after the first few thousand.
    pub cut: u32,
    pub notice: Option<DiffNotice>,
}

pub fn read(root: &Path, change: &FileChange) -> Result<DiffView, String> {
    if change.untracked()
        && let Some(notice) = untracked_notice(&root.join(&change.path))
    {
        return Ok(DiffView {
            path: change.path.clone(),
            lines: Vec::new(),
            added: 0,
            removed: 0,
            cut: 0,
            notice: Some(notice),
        });
    }
    let text = git::diff(root, change).map_err(super::plain::from_error)?;
    let mut lines = parse(&text);
    label_sections(&mut lines, change);
    Ok(view(change.path.clone(), lines))
}

fn untracked_notice(path: &Path) -> Option<DiffNotice> {
    let bytes = std::fs::metadata(path).map(|meta| meta.len()).ok()?;
    if bytes > LARGEST_SHOWN {
        return Some(DiffNotice::TooLarge {
            bytes: bytes as f64,
        });
    }
    let content = std::fs::read(path).ok()?;
    let text = std::str::from_utf8(&content).is_ok() && !content.contains(&0);
    (!text).then_some(DiffNotice::Binary)
}

fn view(path: String, mut lines: Vec<DiffLine>) -> DiffView {
    let count = |kind| lines.iter().filter(|line| line.kind == kind).count() as u32;
    let (added, removed) = (count(DiffLineKind::Added), count(DiffLineKind::Removed));
    let cut = lines.len().saturating_sub(MOST_LINES) as u32;
    lines.truncate(MOST_LINES);
    DiffView {
        path,
        lines,
        added,
        removed,
        cut,
        notice: None,
    }
}

/// Parse `git diff` output (or an untracked file's lines, all starting with `+`).
pub fn parse(text: &str) -> Vec<DiffLine> {
    let mut lines = Vec::new();
    let (mut old, mut new) = (0u32, 1u32);
    // Between `diff --git` and the first `@@`: "--- a/x" there is a header, while inside
    // a hunk it is a removed line that starts with "-- ".
    let mut in_header = false;
    for raw in text.lines() {
        if raw.starts_with("diff --git ") {
            in_header = true;
            lines.push(line(DiffLineKind::Section, "", None, None));
            continue;
        }
        if let Some((old_start, new_start)) = hunk_starts(raw) {
            in_header = false;
            (old, new) = (old_start, new_start);
            lines.push(line(DiffLineKind::Hunk, raw, None, None));
            continue;
        }
        if in_header {
            if let Some(note) = header_note(raw) {
                lines.push(line(DiffLineKind::Note, note, None, None));
            }
            continue;
        }
        let (kind, text) = split_marker(raw);
        let numbers = match kind {
            DiffLineKind::Added => (None, Some(new)),
            DiffLineKind::Removed => (Some(old), None),
            DiffLineKind::Context => (Some(old), Some(new)),
            _ => (None, None),
        };
        old += u32::from(numbers.0.is_some());
        new += u32::from(numbers.1.is_some());
        lines.push(line(kind, text, numbers.0, numbers.1));
    }
    lines
}

fn line(kind: DiffLineKind, text: &str, old_line: Option<u32>, new_line: Option<u32>) -> DiffLine {
    DiffLine {
        kind,
        text: text.to_string(),
        old_line,
        new_line,
    }
}

fn split_marker(raw: &str) -> (DiffLineKind, &str) {
    if let Some(rest) = raw.strip_prefix('+') {
        (DiffLineKind::Added, rest)
    } else if let Some(rest) = raw.strip_prefix('-') {
        (DiffLineKind::Removed, rest)
    } else if raw.starts_with('\\') {
        (DiffLineKind::Note, raw.trim_start_matches("\\ "))
    } else {
        (DiffLineKind::Context, raw.strip_prefix(' ').unwrap_or(raw))
    }
}

/// `@@ -12,4 +12,6 @@` → (12, 12).
fn hunk_starts(raw: &str) -> Option<(u32, u32)> {
    let ranges = raw.strip_prefix("@@ -")?.split(" @@").next()?;
    let (old, new) = ranges.split_once(" +")?;
    let start = |range: &str| range.split(',').next()?.parse::<u32>().ok();
    Some((start(old)?, start(new)?))
}

/// The file header lines worth showing (a mode change, "Binary files differ"); the
/// rest (`index`, `---`, `+++`, renames) say nothing the row does not.
fn header_note(raw: &str) -> Option<&str> {
    const SHOWN: [&str; 6] = [
        "new file mode",
        "deleted file mode",
        "old mode",
        "new mode",
        "Binary files",
        "GIT binary patch",
    ];
    SHOWN
        .iter()
        .any(|prefix| raw.starts_with(prefix))
        .then_some(raw)
}

/// A file with both staged and unstaged changes comes as two diffs, staged first; say
/// which is which. With one diff there is nothing to tell apart.
fn label_sections(lines: &mut Vec<DiffLine>, change: &FileChange) {
    let sections = lines
        .iter()
        .filter(|line| line.kind == DiffLineKind::Section)
        .count();
    if sections < 2 || !change.staged() {
        lines.retain(|line| line.kind != DiffLineKind::Section);
        return;
    }
    let mut labels = ["Staged", "Not staged yet"].into_iter();
    for line in lines.iter_mut() {
        if line.kind == DiffLineKind::Section {
            line.text = labels.next().unwrap_or("Not staged yet").to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::git::testing::repo;

    const MODIFIED: &str = "diff --git a/train.py b/train.py
index 3b18e51..a9c1c2f 100644
--- a/train.py
+++ b/train.py
@@ -3,3 +3,4 @@ import torch
 lr = 0.1
-epochs = 10
+epochs = 40
+seed = 7
 run()
\\ No newline at end of file
";

    fn kinds(lines: &[DiffLine]) -> Vec<DiffLineKind> {
        lines.iter().map(|line| line.kind).collect()
    }

    #[test]
    fn a_hunk_is_split_into_coloured_lines_with_their_numbers() {
        use DiffLineKind::*;
        let lines = parse(MODIFIED);
        assert_eq!(
            kinds(&lines),
            [Section, Hunk, Context, Removed, Added, Added, Context, Note]
        );
        assert_eq!((lines[2].old_line, lines[2].new_line), (Some(3), Some(3)));
        assert_eq!((lines[3].old_line, lines[3].new_line), (Some(4), None));
        assert_eq!(lines[3].text, "epochs = 10");
        assert_eq!((lines[5].old_line, lines[5].new_line), (None, Some(5)));
        assert_eq!((lines[6].old_line, lines[6].new_line), (Some(5), Some(6)));
        assert_eq!(lines[7].text, "No newline at end of file");
    }

    #[test]
    fn a_line_that_looks_like_a_header_inside_a_hunk_is_still_content() {
        let lines = parse("@@ -1,1 +1,1 @@\n--- a heading rule\n+++ more\n");
        assert_eq!(lines[1].kind, DiffLineKind::Removed);
        assert_eq!(lines[2].kind, DiffLineKind::Added);
    }

    #[test]
    fn both_staged_and_unstaged_changes_are_labelled() {
        let change = FileChange {
            path: "train.py".into(),
            code: "MM".into(),
            original: None,
        };
        let mut lines = parse(&format!("{MODIFIED}{MODIFIED}"));
        label_sections(&mut lines, &change);
        let labels: Vec<&str> = lines
            .iter()
            .filter(|line| line.kind == DiffLineKind::Section)
            .map(|line| line.text.as_str())
            .collect();
        assert_eq!(labels, ["Staged", "Not staged yet"]);
        let mut single = parse(MODIFIED);
        label_sections(&mut single, &change);
        assert!(!single.iter().any(|line| line.kind == DiffLineKind::Section));
    }

    #[test]
    fn an_untracked_text_file_shows_as_all_added() {
        let dir = repo();
        std::fs::write(dir.path().join("notes.md"), "# Notes\nfirst\n").unwrap();
        let change = FileChange {
            path: "notes.md".into(),
            code: "??".into(),
            original: None,
        };
        let view = read(dir.path(), &change).unwrap();
        assert_eq!((view.added, view.removed), (2, 0));
        assert_eq!(view.lines[1].new_line, Some(2));
        assert!(view.notice.is_none());
    }

    #[test]
    fn binary_and_huge_untracked_files_get_a_note_instead() {
        let dir = repo();
        std::fs::write(dir.path().join("weights.bin"), [0u8, 159, 146, 150]).unwrap();
        std::fs::write(dir.path().join("big.csv"), "1,2\n".repeat(200_000)).unwrap();
        let untracked = |path: &str| FileChange {
            path: path.into(),
            code: "??".into(),
            original: None,
        };
        let binary = read(dir.path(), &untracked("weights.bin")).unwrap();
        assert!(matches!(binary.notice, Some(DiffNotice::Binary)));
        let big = read(dir.path(), &untracked("big.csv")).unwrap();
        assert!(matches!(big.notice, Some(DiffNotice::TooLarge { bytes }) if bytes > 500_000.0));
    }

    #[test]
    fn a_very_long_diff_is_cut_and_says_how_much() {
        let text: String = (0..MOST_LINES + 25)
            .map(|n| format!("+line {n}\n"))
            .collect();
        let view = view("data.csv".into(), parse(&text));
        assert_eq!(view.lines.len(), MOST_LINES);
        assert_eq!(view.cut, 25);
        assert_eq!(view.added, (MOST_LINES + 25) as u32);
    }
}
