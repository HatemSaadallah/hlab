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
                text: None,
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
