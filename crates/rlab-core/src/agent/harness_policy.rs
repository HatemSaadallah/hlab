//! Mutable agent orchestration policies: checker remediation prompts, distilled backend
//! handoffs, code-gate failure excerpts, and repeated-refusal loop detection.
//!
//! This module is intentionally separated from protected core invariants (`workflow/`,
//! `checker/`, `runs/budget.rs`) so offline harness optimization can propose narrow,
//! testable diffs here without touching graders or scientific safeguards.

use std::collections::BTreeSet;

use crate::checker::verdict::CheckRecord;
use crate::project::trace::{TraceEvent, TraceKind};
use crate::types::{AgentBackend, Severity};

/// How many identical consecutive errors from the same tool trigger a recovery hint.
pub const REPEAT_REFUSAL_LIMIT: usize = 3;

const MAX_INLINE_FINDINGS: usize = 6;
const MAX_GATE_LINES: usize = 12;

/// Build the remediation message sent to a card's agent after the independent checker
/// fails it. Names the card's actual `current_step` and lists blocker/major findings inline.
pub fn remediation_prompt(card_id: &str, current_step: &str, record: &CheckRecord) -> String {
    let report = format!("research/checks/{card_id}/{:03}.md", record.number);
    let mut lines = vec![format!(
        "The independent checker failed card `{card_id}` (verdict {:03}). Read {report}, fix every blocker and major finding, then complete the `{current_step}` step again so it goes back for review.",
        record.number
    )];
    let mut shown = 0usize;
    for result in &record.results {
        for finding in &result.verdict.findings {
            if finding.severity == Severity::Minor {
                continue;
            }
            if shown == 0 {
                lines.push("Blocking / major findings:".to_string());
            }
            if shown >= MAX_INLINE_FINDINGS {
                lines.push(format!("… see {report} for remaining findings."));
                return lines.join("\n");
            }
            let place = finding.line.map_or_else(
                || finding.file.clone(),
                |line| format!("{}:{line}", finding.file),
            );
            let mut item = format!("- [{:?}] `{place}`: {}", finding.severity, finding.message);
            if !finding.suggested_fix.trim().is_empty() {
                item.push_str(&format!(" (Fix: {})", finding.suggested_fix.trim()));
            }
            lines.push(item);
            shown += 1;
        }
    }
    lines.join("\n")
}

/// Build a distilled handoff prompt when a session switches from `from` to another backend,
/// summarizing recent trace progress so the new backend does not waste turns re-reading
/// raw JSONL history from scratch.
pub fn handoff_prompt(
    from: AgentBackend,
    card_id: &str,
    step: Option<&str>,
    limit_reached: bool,
    trace: &[TraceEvent],
) -> String {
    let reason = if limit_reached {
        format!("{} reached its usage limit", from.label())
    } else {
        format!("the researcher switched this work away from {}", from.label())
    };
    if card_id == crate::agent::LEAD_ID {
        return format!(
            "You are taking over the project lead chat because {reason}. \
             Call `workflow_status` and read `research/decision-log.md` if needed, \
             then continue helping the researcher where {} left off.",
            from.label()
        );
    }
    let step_note = step.map(|s| format!(" on step `{s}`")).unwrap_or_default();
    let mut parts = vec![format!(
        "You are taking over card `{card_id}`{step_note} because {reason}. \
         Continue where {} left off without redoing completed work.",
        from.label()
    )];
    let summary = distill_trace(trace);
    if !summary.is_empty() {
        parts.push(format!("Recent progress from trace:\n{summary}"));
    } else {
        parts.push(format!(
            "Inspect existing workspace files and `research/traces/{card_id}.jsonl` if needed."
        ));
    }
    parts.join("\n\n")
}

fn distill_trace(trace: &[TraceEvent]) -> String {
    let mut files = BTreeSet::new();
    let mut notes = Vec::new();
    for event in trace {
        match &event.kind {
            TraceKind::FileProduced { path, .. } => {
                files.insert(path.clone());
            }
            TraceKind::StepDone => notes.push(format!("- Completed step `{}`", event.step)),
            TraceKind::Gate {
                gate,
                passed: false,
                reasons,
            } => notes.push(format!("- Gate {gate} failed: {}", reasons.join("; "))),
            TraceKind::Gate {
                gate,
                passed: true,
                ..
            } => notes.push(format!("- Gate {gate} passed")),
            TraceKind::Question {
                text,
                answer: Some(answer),
            } => notes.push(format!("- Researcher answered “{text}”: {answer}")),
            TraceKind::Verdict {
                number,
                passed,
                summary,
            } => {
                let word = if *passed { "passed" } else { "failed" };
                notes.push(format!("- Checker verdict {number:03} {word}: {summary}"));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if !files.is_empty() {
        let list: Vec<String> = files.into_iter().take(10).collect();
        out.push(format!("- Files already produced: {}", list.join(", ")));
    }
    let start = notes.len().saturating_sub(5);
    out.extend(notes.into_iter().skip(start));
    out.join("\n")
}

/// Extract high-signal failure lines from a failing code-gate command (pytest, pyright,
/// ruff) so file:line errors are visible on the first refusal.
pub fn format_code_gate_failure(command: &str, stdout: &str, stderr: &str) -> String {
    let combined = if stderr.is_empty() {
        stdout.to_string()
    } else if stdout.is_empty() {
        stderr.to_string()
    } else {
        format!("{stdout}\n{stderr}")
    };
    let lines: Vec<&str> = combined
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return format!("`{command}` failed (no output)");
    }
    let mut picked: Vec<&str> = Vec::new();
    for &line in &lines {
        if is_diagnostic_line(line) && !picked.contains(&line) {
            picked.push(line);
            if picked.len() >= MAX_GATE_LINES - 2 {
                break;
            }
        }
    }
    for &line in lines.iter().rev().take(3).collect::<Vec<_>>().into_iter().rev() {
        if !picked.contains(&line) && picked.len() < MAX_GATE_LINES {
            picked.push(line);
        }
    }
    if picked.is_empty() {
        picked = lines
            .iter()
            .rev()
            .take(MAX_GATE_LINES)
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
    }
    format!("`{command}` failed: {}", picked.join(" | "))
}

fn is_diagnostic_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    line.starts_with("FAILED ")
        || line.starts_with("ERROR ")
        || line.starts_with("E   ")
        || lower.contains("error:")
        || lower.contains("assertionerror")
        || lower.contains("traceback")
        || line.contains(".py:")
}

/// Detects when an agent repeats the same failing tool call in a loop and returns a
/// concise recovery hint.
#[derive(Debug, Default)]
pub struct RefusalTracker {
    last_key: Option<(String, String)>,
    streak: usize,
}

impl RefusalTracker {
    pub fn record(&mut self, tool_name: &str, text: &str, is_error: bool) -> Option<String> {
        if !is_error {
            self.last_key = None;
            self.streak = 0;
            return None;
        }
        let signature: String = text.trim().chars().take(160).collect();
        let key = (tool_name.to_string(), signature);
        if self.last_key.as_ref() == Some(&key) {
            self.streak += 1;
        } else {
            self.last_key = Some(key);
            self.streak = 1;
        }
        if self.streak == REPEAT_REFUSAL_LIMIT {
            Some(format!(
                "You repeated the same failing `{tool_name}` call {} times in a row. \
                 Stop retrying unchanged: inspect the exact error, fix the root cause, \
                 or call `report_blocked` / `ask_user` if something is genuinely missing.",
                self.streak
            ))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::checker::verdict::{CheckerResult, Finding, Verdict};

    fn sample_failed_record() -> CheckRecord {
        CheckRecord {
            number: 2,
            card: "e0001-prep".into(),
            passed: false,
            reviewed: BTreeMap::new(),
            results: vec![CheckerResult {
                checker: "codex".into(),
                passed: false,
                verdict: Verdict {
                    verdict: "fail".into(),
                    summary: "Missing claim frontmatter and leaky scaler.".into(),
                    findings: vec![
                        Finding {
                            severity: Severity::Blocker,
                            file: "src/prep.py".into(),
                            line: Some(42),
                            message: "Scaler fit on full dataset before split.".into(),
                            suggested_fix: "Fit scaler on train split only.".into(),
                        },
                        Finding {
                            severity: Severity::Minor,
                            file: "README.md".into(),
                            line: None,
                            message: "Typo in heading.".into(),
                            suggested_fix: "Fix typo.".into(),
                        },
                    ],
                },
            }],
        }
    }

    #[test]
    fn remediation_prompt_names_actual_step_and_blocker_findings() {
        let prompt = remediation_prompt("e0001-prep", "work", &sample_failed_record());
        assert!(prompt.contains("complete the `work` step"), "{prompt}");
        assert!(!prompt.contains("`lint`"), "{prompt}");
        assert!(prompt.contains("research/checks/e0001-prep/002.md"), "{prompt}");
        assert!(prompt.contains("src/prep.py:42"), "{prompt}");
        assert!(prompt.contains("Scaler fit on full dataset"), "{prompt}");
        assert!(!prompt.contains("Typo in heading"), "minor findings omitted");
    }

    #[test]
    fn handoff_prompt_distills_produced_files_and_gate_failures() {
        let trace = vec![
            TraceEvent::now(
                "e0001-prep",
                "work",
                TraceKind::FileProduced {
                    path: "src/prep.py".into(),
                    sha256: "abc".into(),
                },
            ),
            TraceEvent::now(
                "e0001-prep",
                "work",
                TraceKind::Gate {
                    gate: "G3".into(),
                    passed: false,
                    reasons: vec!["pyright failed".into()],
                },
            ),
        ];
        let prompt = handoff_prompt(
            AgentBackend::Claude,
            "e0001-prep",
            Some("work"),
            true,
            &trace,
        );
        assert!(prompt.contains("Claude"));
        assert!(prompt.contains("usage limit"));
        assert!(prompt.contains("src/prep.py"));
        assert!(prompt.contains("G3 failed: pyright failed"));
    }

    #[test]
    fn code_gate_formatter_keeps_diagnostic_lines_from_long_pytest_output() {
        let mut stdout = String::from("============================= test session starts =============================\n");
        stdout.push_str("FAILED tests/test_model.py::test_loss - AssertionError: 0.9 != 0.4\n");
        stdout.push_str("src/model.py:88: error: Argument 1 has incompatible type\n");
        for i in 0..20 {
            stdout.push_str(&format!("info noise line {i}\n"));
        }
        stdout.push_str("1 failed, 12 passed in 0.42s\n");

        let formatted = format_code_gate_failure("uv run pytest -q", &stdout, "");
        assert!(formatted.contains("FAILED tests/test_model.py::test_loss"), "{formatted}");
        assert!(formatted.contains("src/model.py:88"), "{formatted}");
        assert!(formatted.contains("1 failed, 12 passed"), "{formatted}");
    }

    #[test]
    fn refusal_tracker_triggers_only_after_three_identical_failures() {
        let mut tracker = RefusalTracker::default();
        assert!(tracker.record("mcp__rlab__complete_step", "missing result.md", true).is_none());
        assert!(tracker.record("mcp__rlab__complete_step", "missing result.md", true).is_none());
        let hint = tracker.record("mcp__rlab__complete_step", "missing result.md", true);
        assert!(hint.is_some());
        assert!(hint.unwrap().contains("3 times"));

        // A successful call resets the streak.
        assert!(tracker.record("mcp__rlab__complete_step", "Done.", false).is_none());
        assert!(tracker.record("mcp__rlab__complete_step", "missing result.md", true).is_none());
    }
}
