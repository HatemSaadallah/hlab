//! Protected admission guardrails and raw-trace weakness mining for offline harness
//! optimization (*Self-Harness* / *Meta-Harness*).
//!
//! This file is part of the protected mechanism layer: candidate harness diffs may never
//! modify it, and `check_changes` rejects any change touching protected files.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::checker::verdict::CheckRecord;
use crate::error::{Error, Result};
use crate::project::trace::{self, TraceEvent, TraceKind};
use crate::types::Severity;

/// Exact repo-relative paths and prefixes that an offline harness optimizer is allowed
/// to modify. Everything else (gates, checkers, budgets, guardrails, tests) is read-only.
pub const MUTABLE_ALLOWLIST: [&str; 3] = [
    "assets/prompts/",
    "crates/rlab-core/src/agent/harness_policy.rs",
    "crates/rlab-core/src/agent/subagents.rs",
];

/// Default maximum allowed relative growth of prompt bytes in one candidate patch (RRSI).
pub const MAX_PROMPT_GROWTH_RATIO: f64 = 0.15;

/// How one path differs between the base revision and the candidate working tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub kind: ChangeKind,
}

/// Parse `git diff --name-status --no-renames -z` output. With renames off, a rename
/// shows up as a deletion plus an addition, so both paths are checked.
pub fn parse_name_status_z(output: &str) -> std::result::Result<Vec<Change>, String> {
    let mut fields = output.split('\0').filter(|field| !field.is_empty());
    let mut changes = Vec::new();
    while let Some(status) = fields.next() {
        let path = fields
            .next()
            .ok_or_else(|| format!("git status `{status}` has no path"))?;
        let kind = match status.chars().next() {
            Some('A') => ChangeKind::Added,
            Some('D') => ChangeKind::Deleted,
            Some('M' | 'T') => ChangeKind::Modified,
            _ => return Err(format!("unexpected git status `{status}` for `{path}`")),
        };
        changes.push(Change {
            path: path.to_string(),
            kind,
        });
    }
    Ok(changes)
}

/// Verify that a candidate only adds or edits files inside [`MUTABLE_ALLOWLIST`].
/// Deleting even a mutable file is refused: removing prompts would also defeat the
/// parsimony check. Returns one reason per rejected path.
pub fn check_changes(changes: &[Change]) -> std::result::Result<(), Vec<String>> {
    let rejected: Vec<String> = changes
        .iter()
        .filter_map(|change| {
            if !is_mutable_path(&change.path) {
                Some(format!("{} (protected)", change.path))
            } else if change.kind == ChangeKind::Deleted {
                Some(format!("{} (deleted)", change.path))
            } else {
                None
            }
        })
        .collect();
    if rejected.is_empty() {
        Ok(())
    } else {
        Err(rejected)
    }
}

/// Verify that every changed path in a candidate harness diff falls inside
/// [`MUTABLE_ALLOWLIST`]. Returns the rejected paths on failure.
pub fn check_diff_allowlist(changed_paths: &[&str]) -> std::result::Result<(), Vec<String>> {
    let rejected: Vec<String> = changed_paths
        .iter()
        .copied()
        .filter(|path| !is_mutable_path(path))
        .map(str::to_string)
        .collect();
    if rejected.is_empty() {
        Ok(())
    } else {
        Err(rejected)
    }
}

/// Paths are matched exactly as git reports them: whitespace and control characters
/// are not trimmed away (a file named "\nassets/prompts/x" is not a prompt).
fn is_mutable_path(path: &str) -> bool {
    let normalized = path.strip_prefix("./").unwrap_or(path);
    if normalized.is_empty() || normalized.contains("..") || normalized.contains(char::is_control) {
        return false;
    }
    MUTABLE_ALLOWLIST.iter().any(|allowed| {
        if allowed.ends_with('/') {
            normalized.starts_with(allowed)
        } else {
            normalized == *allowed
        }
    })
}

/// Enforce the RRSI parsimony ceiling so candidate harness patches cannot bloat prompts
/// unboundedly. Prompts vanishing entirely is refused too.
pub fn check_prompt_parsimony(
    baseline_bytes: usize,
    candidate_bytes: usize,
    max_growth_ratio: f64,
) -> std::result::Result<(), String> {
    if baseline_bytes > 0 && candidate_bytes == 0 {
        return Err(format!(
            "the candidate has no prompt bytes left (baseline {baseline_bytes} bytes)"
        ));
    }
    if baseline_bytes == 0 || candidate_bytes <= baseline_bytes {
        return Ok(());
    }
    let ratio = (candidate_bytes - baseline_bytes) as f64 / baseline_bytes as f64;
    if ratio > max_growth_ratio {
        return Err(format!(
            "prompt size grew by {:.1}% ({baseline_bytes} -> {candidate_bytes} bytes), exceeding the {:.1}% parsimony ceiling",
            ratio * 100.0,
            max_growth_ratio * 100.0
        ));
    }
    Ok(())
}

/// Structured weakness-mining summary over a project's raw traces and checker verdicts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WeaknessReport {
    pub cards_scanned: usize,
    pub total_tool_calls: usize,
    pub gate_failures: BTreeMap<String, usize>,
    pub gate_failure_reasons: Vec<String>,
    pub checker_passes: usize,
    pub checker_fails: usize,
    pub top_findings: Vec<String>,
    /// Verdict files that exist but could not be parsed, with the parse error.
    pub unreadable_verdicts: Vec<String>,
}

impl WeaknessReport {
    pub fn markdown(&self) -> String {
        let mut lines = vec![
            "# Harness Weakness-Mining Report".to_string(),
            String::new(),
            format!("- Cards scanned: {}", self.cards_scanned),
            format!("- Total tool calls: {}", self.total_tool_calls),
            format!(
                "- Checker verdicts: {} passed, {} failed",
                self.checker_passes, self.checker_fails
            ),
        ];
        let gates: Vec<String> = self
            .gate_failures
            .iter()
            .map(|(gate, count)| format!("`{gate}`: {count}"))
            .collect();
        push_section(&mut lines, "Gate failures", &gates);
        push_section(
            &mut lines,
            "Raw gate failure reasons",
            &self.gate_failure_reasons,
        );
        push_section(
            &mut lines,
            "Blocker & major checker findings",
            &self.top_findings,
        );
        push_section(
            &mut lines,
            "Unreadable verdict files",
            &self.unreadable_verdicts,
        );
        lines.join("\n")
    }
}

fn push_section(lines: &mut Vec<String>, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    lines.push(String::new());
    lines.push(format!("## {title}"));
    for item in items.iter().take(20) {
        lines.push(format!("- {item}"));
    }
}

/// Scan the project's traces (`*.jsonl`) and checker verdicts (`<card>/*.json`) to
/// cluster recurring process failures without compressing away raw failure reasons.
pub fn mine_trace_weaknesses(root: &Path) -> Result<WeaknessReport> {
    let mut report = WeaknessReport::default();
    let traces_dir = crate::project::layout::traces_dir(root);
    for path in sorted_entries(&traces_dir, |path| has_extension(path, "jsonl"))? {
        report.cards_scanned += 1;
        for event in trace::read(&path)? {
            add_trace_event(&mut report, event);
        }
    }
    let checks_dir = crate::project::layout::checks_dir(root);
    for card_dir in sorted_entries(&checks_dir, Path::is_dir)? {
        for path in sorted_entries(&card_dir, |path| has_extension(path, "json"))? {
            add_verdict_file(&mut report, &path)?;
        }
    }
    Ok(report)
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|ext| ext == extension)
}

/// The entries of `dir` that match `keep`, sorted by path. A missing directory is empty.
fn sorted_entries(dir: &Path, keep: impl Fn(&Path) -> bool) -> Result<Vec<std::path::PathBuf>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(Error::io(dir))? {
        let path = entry.map_err(Error::io(dir))?.path();
        if keep(&path) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

fn add_trace_event(report: &mut WeaknessReport, event: TraceEvent) {
    match event.kind {
        TraceKind::ToolCall { .. } => report.total_tool_calls += 1,
        TraceKind::Gate {
            gate,
            passed: false,
            reasons,
        } => {
            *report.gate_failures.entry(gate.clone()).or_insert(0) += 1;
            for reason in reasons {
                report
                    .gate_failure_reasons
                    .push(format!("[{}/{}] {reason}", event.card, gate));
            }
        }
        _ => {}
    }
}

fn add_verdict_file(report: &mut WeaknessReport, path: &Path) -> Result<()> {
    let text = std::fs::read_to_string(path).map_err(Error::io(path))?;
    let record = match serde_json::from_str::<CheckRecord>(&text) {
        Ok(record) => record,
        Err(err) => {
            report
                .unreadable_verdicts
                .push(format!("`{}`: {err}", path.display()));
            return Ok(());
        }
    };
    if record.passed {
        report.checker_passes += 1;
    } else {
        report.checker_fails += 1;
    }
    for result in &record.results {
        for finding in &result.verdict.findings {
            if finding.severity == Severity::Minor {
                continue;
            }
            let place = finding.line.map_or(finding.file.clone(), |line| {
                format!("{}:{line}", finding.file)
            });
            report.top_findings.push(format!(
                "[{} #{:03} {}] `{place}`: {}",
                record.card,
                record.number,
                severity_label(finding.severity),
                finding.message
            ));
        }
    }
    Ok(())
}

fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Blocker => "blocker",
        Severity::Major => "major",
        Severity::Minor => "minor",
    }
}

#[cfg(test)]
mod tests;
