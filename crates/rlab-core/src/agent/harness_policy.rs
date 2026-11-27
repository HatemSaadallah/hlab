//! Mutable agent orchestration policies: checker remediation prompts, distilled backend
//! handoffs, code-gate failure excerpts, and repeated-refusal loop detection.
//!
//! This module is intentionally separated from protected core invariants (`workflow/`,
//! `checker/`, `runs/budget.rs`) so offline harness optimization can propose narrow,
//! testable diffs here without touching graders or scientific safeguards.

use std::collections::HashMap;
use std::path::Path;

use crate::checker::verdict::CheckRecord;
use crate::project::trace::{Role, TraceEvent, TraceKind};
use crate::project::{decisions, layout};
use crate::types::{AgentBackend, Severity};

/// How many identical refusals of the same tool call trigger a recovery hint.
pub const REPEAT_REFUSAL_LIMIT: usize = 3;

const MAX_INLINE_FINDINGS: usize = 6;
const MAX_GATE_LINES: usize = 12;
/// Produced files listed in a handoff; the rest are counted.
const MAX_HANDOFF_FILES: usize = 25;
/// Most recent agent messages quoted in a handoff.
const MAX_HANDOFF_MESSAGES: usize = 6;
/// Most recent milestones (steps, gates, verdicts, answers) quoted in a handoff.
const MAX_HANDOFF_NOTES: usize = 12;
/// Error text compared when deciding whether two refusals are the same.
const REFUSAL_SIGNATURE_CHARS: usize = 160;

/// Build the remediation message sent to a card's agent after the independent checker
/// fails it. Names the card's actual `current_step` and lists blocker/major findings inline.
pub fn remediation_prompt(card_id: &str, current_step: &str, record: &CheckRecord) -> String {
    let report = format!(".rlab/checks/{card_id}/{:03}.md", record.number);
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
    let previous = from.label();
    let reason = if limit_reached {
        format!("{previous} reached its usage limit")
    } else {
        format!("the researcher switched this work away from {previous}")
    };
    let decision_log = decisions::path(Path::new(""));
    if card_id == crate::agent::LEAD_ID {
        return format!(
            "You are taking over the project lead chat because {reason}. \
             Call `workflow_status` and read `{}` for the decisions made so far, \
             then continue helping the researcher where {previous} left off.",
            decision_log.display()
        );
    }
    let step_note = step.map(|s| format!(" on step `{s}`")).unwrap_or_default();
    let intro = format!(
        "You are taking over card `{card_id}`{step_note} because {reason}. \
         Continue where {previous} left off without redoing completed work."
    );
    let mut parts = vec![intro, reading_list(card_id, &decision_log)];
    let summary = distill_trace(trace);
    if !summary.is_empty() {
        parts.push(format!("Recent progress from the trace:\n{summary}"));
    }
    parts.join("\n\n")
}

/// What the new agent reads before continuing: the same sources the previous one had.
fn reading_list(card_id: &str, decision_log: &Path) -> String {
    let card = layout::cards_dir(Path::new("")).join(format!("{card_id}.md"));
    let trace = layout::traces_dir(Path::new("")).join(format!("{card_id}.jsonl"));
    let workflow = layout::workflow_path(Path::new(""));
    [
        "Before continuing, read:".to_string(),
        format!("- the card, `{}`", card.display()),
        format!(
            "- the approved plan for this substep (call `substep_details`, or read `{}`)",
            workflow.display()
        ),
        format!("- the full trace of the work so far, `{}`", trace.display()),
        format!("- the decision log, `{}`", decision_log.display()),
        "- the files already produced (listed below when the trace has any)".to_string(),
    ]
    .join("\n")
}

fn distill_trace(trace: &[TraceEvent]) -> String {
    let mut out = Vec::new();
    if let Some(files) = produced_files(trace) {
        out.push(files);
    }
    let messages = recent_agent_messages(trace);
    if !messages.is_empty() {
        out.push(format!(
            "- Last messages from the previous agent:\n{}",
            messages.join("\n")
        ));
    }
    let notes = milestones(trace);
    let start = notes.len().saturating_sub(MAX_HANDOFF_NOTES);
    out.extend(notes.into_iter().skip(start));
    out.join("\n")
}

/// Every produced file once, most recently produced first, capped with a count.
fn produced_files(trace: &[TraceEvent]) -> Option<String> {
    let mut files: Vec<&str> = Vec::new();
    for event in trace.iter().rev() {
        if let TraceKind::FileProduced { path, .. } = &event.kind
            && !files.contains(&path.as_str())
        {
            files.push(path);
        }
    }
    if files.is_empty() {
        return None;
    }
    let shown: Vec<&str> = files.iter().take(MAX_HANDOFF_FILES).copied().collect();
    let mut line = format!("- Files already produced: {}", shown.join(", "));
    let hidden = files.len() - shown.len();
    if hidden > 0 {
        line.push_str(&format!(" and {hidden} more (see the trace)"));
    }
    Some(line)
}

fn recent_agent_messages(trace: &[TraceEvent]) -> Vec<String> {
    let messages: Vec<String> = trace
        .iter()
        .filter_map(|event| match &event.kind {
            TraceKind::Message {
                role: Role::Agent,
                summary,
                ..
            } if !summary.trim().is_empty() => Some(format!("  - {}", summary.trim())),
            _ => None,
        })
        .collect();
    let start = messages.len().saturating_sub(MAX_HANDOFF_MESSAGES);
    messages.into_iter().skip(start).collect()
}

/// Completed steps, gates, checker verdicts and the researcher's answers, in trace order.
fn milestones(trace: &[TraceEvent]) -> Vec<String> {
    trace
        .iter()
        .filter_map(|event| match &event.kind {
            TraceKind::StepDone => Some(format!("- Completed step `{}`", event.step)),
            TraceKind::Gate {
                gate,
                passed: false,
                reasons,
            } => Some(format!("- Gate {gate} failed: {}", reasons.join("; "))),
            TraceKind::Gate {
                gate, passed: true, ..
            } => Some(format!("- Gate {gate} passed")),
            TraceKind::Question {
                text,
                answer: Some(answer),
            } => Some(format!("- Researcher answered “{text}”: {answer}")),
            TraceKind::Verdict {
                number,
                passed,
                summary,
            } => {
                let word = if *passed { "passed" } else { "failed" };
                Some(format!("- Checker verdict {number:03} {word}: {summary}"))
            }
            _ => None,
        })
        .collect()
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
    for &line in lines
        .iter()
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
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

/// Detects when an agent keeps making a tool call that is refused with the same error and
/// returns a concise recovery hint.
///
/// Refusals are counted per tool and error text. Successful calls of other tools do not
/// reset the count: the usual loop is reading a file (which succeeds) and then calling
/// `complete_step` again unchanged (which is refused again).
#[derive(Debug, Default)]
pub struct RefusalTracker {
    counts: HashMap<(String, String), usize>,
}

impl RefusalTracker {
    /// Record a tool result. `can_ask_user` says whether the session has the `ask_user`
    /// tool, so the hint never points at a tool the agent lacks.
    pub fn record(
        &mut self,
        tool_name: &str,
        text: &str,
        is_error: bool,
        can_ask_user: bool,
    ) -> Option<String> {
        if !is_error {
            self.counts.retain(|(tool, _), _| tool != tool_name);
            return None;
        }
        let signature: String = text.trim().chars().take(REFUSAL_SIGNATURE_CHARS).collect();
        let count = self
            .counts
            .entry((tool_name.to_string(), signature))
            .or_default();
        *count += 1;
        if !count.is_multiple_of(REPEAT_REFUSAL_LIMIT) {
            return None;
        }
        let escape = if can_ask_user {
            "call `report_blocked`, or `ask_user` if only the researcher can answer"
        } else {
            "call `report_blocked`"
        };
        Some(format!(
            "The `{tool_name}` call has been refused {count} times with the same error. \
             Stop retrying it unchanged: read the exact error, fix its cause, \
             or {escape} if something is genuinely missing."
        ))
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
        assert!(
            prompt.contains(".rlab/checks/e0001-prep/002.md"),
            "{prompt}"
        );
        assert!(prompt.contains("src/prep.py:42"), "{prompt}");
        assert!(prompt.contains("Scaler fit on full dataset"), "{prompt}");
        assert!(
            !prompt.contains("Typo in heading"),
            "minor findings omitted"
        );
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
        let mut stdout = String::from(
            "============================= test session starts =============================\n",
        );
        stdout.push_str("FAILED tests/test_model.py::test_loss - AssertionError: 0.9 != 0.4\n");
        stdout.push_str("src/model.py:88: error: Argument 1 has incompatible type\n");
        for i in 0..20 {
            stdout.push_str(&format!("info noise line {i}\n"));
        }
        stdout.push_str("1 failed, 12 passed in 0.42s\n");

        let formatted = format_code_gate_failure("uv run pytest -q", &stdout, "");
        assert!(
            formatted.contains("FAILED tests/test_model.py::test_loss"),
            "{formatted}"
        );
        assert!(formatted.contains("src/model.py:88"), "{formatted}");
        assert!(formatted.contains("1 failed, 12 passed"), "{formatted}");
    }

    const COMPLETE: &str = "mcp__rlab__complete_step";
    const REFUSED: &str = "missing result.md";

    #[test]
    fn handoff_prompt_always_lists_card_plan_trace_and_decision_log() {
        let prompt = handoff_prompt(AgentBackend::Codex, "e0001-prep", Some("work"), false, &[]);
        assert!(prompt.contains(".rlab/cards/e0001-prep.md"), "{prompt}");
        assert!(prompt.contains("substep_details"), "{prompt}");
        assert!(prompt.contains(".rlab/workflow.json"), "{prompt}");
        assert!(prompt.contains(".rlab/traces/e0001-prep.jsonl"), "{prompt}");
        let log = decisions::path(Path::new("")).display().to_string();
        assert!(prompt.contains(&log), "{prompt}");
    }

    #[test]
    fn lead_handoff_points_at_the_decision_log() {
        let prompt = handoff_prompt(AgentBackend::Claude, crate::agent::LEAD_ID, None, true, &[]);
        let log = decisions::path(Path::new("")).display().to_string();
        assert!(prompt.contains(&log), "{prompt}");
        assert!(prompt.contains("workflow_status"), "{prompt}");
    }

    #[test]
    fn handoff_prompt_quotes_recent_agent_messages() {
        let trace: Vec<TraceEvent> = (0..8)
            .map(|index| {
                let kind = TraceKind::Message {
                    session: "s".into(),
                    uuid: format!("u{index}"),
                    role: Role::Agent,
                    summary: format!("message {index}"),
                };
                TraceEvent::now("e0001-prep", "work", kind)
            })
            .collect();
        let prompt = handoff_prompt(AgentBackend::Claude, "e0001-prep", None, true, &trace);
        assert!(prompt.contains("message 7"), "{prompt}");
        assert!(prompt.contains("message 2"), "{prompt}");
        assert!(!prompt.contains("message 1"), "{prompt}");
    }

    #[test]
    fn handoff_prompt_lists_files_newest_first_once_and_counts_the_rest() {
        let mut trace: Vec<TraceEvent> = (0..30)
            .map(|index| {
                let kind = TraceKind::FileProduced {
                    path: format!("out/f{index:02}.csv"),
                    sha256: "x".into(),
                };
                TraceEvent::now("e0001-prep", "work", kind)
            })
            .collect();
        let again = TraceKind::FileProduced {
            path: "out/f00.csv".into(),
            sha256: "y".into(),
        };
        trace.push(TraceEvent::now("e0001-prep", "work", again));
        let prompt = handoff_prompt(AgentBackend::Claude, "e0001-prep", None, true, &trace);
        let files = prompt
            .lines()
            .find(|line| line.contains("Files already produced"))
            .unwrap();
        assert!(files.contains("Files already produced: out/f00.csv, out/f29.csv"));
        assert_eq!(files.matches("out/f00.csv").count(), 1);
        assert!(files.contains("and 5 more"), "{files}");
    }

    #[test]
    fn refusal_hint_fires_despite_other_tools_succeeding_in_between() {
        let mut tracker = RefusalTracker::default();
        let mut hint = None;
        for _ in 0..REPEAT_REFUSAL_LIMIT {
            assert!(
                tracker
                    .record("Read", "file contents", false, true)
                    .is_none()
            );
            hint = tracker.record(COMPLETE, REFUSED, true, true);
        }
        let hint = hint.expect("the third identical refusal gives a hint");
        assert!(hint.contains("3 times"), "{hint}");
    }

    #[test]
    fn refusal_count_resets_when_the_same_tool_succeeds() {
        let mut tracker = RefusalTracker::default();
        tracker.record(COMPLETE, REFUSED, true, true);
        tracker.record(COMPLETE, REFUSED, true, true);
        assert!(tracker.record(COMPLETE, "Done.", false, true).is_none());
        assert!(tracker.record(COMPLETE, REFUSED, true, true).is_none());
    }

    #[test]
    fn refusal_hint_mentions_ask_user_only_when_the_session_has_it() {
        let mut with_ask = RefusalTracker::default();
        let mut without_ask = RefusalTracker::default();
        let mut hints = (None, None);
        for _ in 0..REPEAT_REFUSAL_LIMIT {
            hints.0 = with_ask.record(COMPLETE, REFUSED, true, true);
            hints.1 = without_ask.record(COMPLETE, REFUSED, true, false);
        }
        let (with_ask, without_ask) = (hints.0.unwrap(), hints.1.unwrap());
        assert!(with_ask.contains("ask_user"), "{with_ask}");
        assert!(!without_ask.contains("ask_user"), "{without_ask}");
        assert!(without_ask.contains("report_blocked"), "{without_ask}");
    }
}
