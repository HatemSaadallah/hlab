use super::*;
use crate::checker::verdict::{CheckRecord, CheckerResult, Finding, Verdict};
use crate::project::trace::{self, TraceEvent, TraceKind};
use crate::types::Severity;

fn change(path: &str, kind: ChangeKind) -> Change {
    Change {
        path: path.into(),
        kind,
    }
}

#[test]
fn allowlist_accepts_mutable_harness_files_and_rejects_protected_ones() {
    assert!(
        check_diff_allowlist(&[
            "assets/prompts/agent.md",
            "crates/rlab-core/src/agent/harness_policy.rs",
            "crates/rlab-core/src/agent/subagents.rs",
        ])
        .is_ok()
    );
    let rejected = check_diff_allowlist(&[
        "assets/prompts/agent.md",
        "crates/rlab-core/src/workflow/claims.rs",
        "crates/rlab-core/src/checker/mod.rs",
        "crates/rlab-core/src/agent/harness_guard.rs",
    ])
    .unwrap_err();
    assert_eq!(rejected.len(), 3);
    assert!(rejected.contains(&"crates/rlab-core/src/workflow/claims.rs".to_string()));
    assert!(rejected.contains(&"crates/rlab-core/src/agent/harness_guard.rs".to_string()));
}

#[test]
fn deleting_a_mutable_prompt_is_rejected() {
    let changes = [
        change("assets/prompts/agent.md", ChangeKind::Modified),
        change("assets/prompts/lead.md", ChangeKind::Deleted),
        change("assets/prompts/new.md", ChangeKind::Added),
    ];
    let rejected = check_changes(&changes).unwrap_err();
    assert_eq!(
        rejected,
        vec!["assets/prompts/lead.md (deleted)".to_string()]
    );
}

#[test]
fn rename_out_of_the_allowlist_is_seen_as_two_paths() {
    let output = "D\0assets/prompts/agent.md\0A\0crates/rlab-core/src/gate.rs\0";
    let changes = parse_name_status_z(output).unwrap();
    assert_eq!(changes.len(), 2);
    let rejected = check_changes(&changes).unwrap_err();
    assert_eq!(rejected.len(), 2);
}

#[test]
fn paths_are_not_trimmed_into_the_allowlist() {
    let changes = [
        change("\nassets/prompts/payload.rs", ChangeKind::Added),
        change(" assets/prompts/a.md", ChangeKind::Added),
    ];
    assert_eq!(check_changes(&changes).unwrap_err().len(), 2);
}

#[test]
fn unknown_git_status_is_an_error() {
    assert!(parse_name_status_z("X\0a.md\0").is_err());
    assert!(parse_name_status_z("M\0").is_err());
}

#[test]
fn parsimony_gate_rejects_prompt_bloat_above_budget() {
    assert!(check_prompt_parsimony(1000, 1150, MAX_PROMPT_GROWTH_RATIO).is_ok());
    assert!(check_prompt_parsimony(1000, 900, MAX_PROMPT_GROWTH_RATIO).is_ok());
    let err = check_prompt_parsimony(1000, 1200, MAX_PROMPT_GROWTH_RATIO).unwrap_err();
    assert!(err.contains("20.0%"), "{err}");
}

#[test]
fn parsimony_gate_rejects_all_prompts_removed() {
    assert!(check_prompt_parsimony(1000, 0, MAX_PROMPT_GROWTH_RATIO).is_err());
}

fn failed_record() -> CheckRecord {
    CheckRecord {
        number: 1,
        card: "e0001".into(),
        passed: false,
        reviewed: BTreeMap::new(),
        results: vec![CheckerResult {
            checker: "codex".into(),
            passed: false,
            verdict: Verdict {
                verdict: "fail".into(),
                summary: "Leaky split".into(),
                findings: vec![Finding {
                    severity: Severity::Blocker,
                    file: "src/data.py".into(),
                    line: Some(12),
                    message: "Test rows leaked into train.".into(),
                    suggested_fix: "Split before scaling.".into(),
                }],
            },
        }],
    }
}

#[test]
fn trace_miner_aggregates_gate_failures_and_checker_findings() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join(".rlab/traces/e0001.jsonl");
    let tool = TraceKind::ToolCall {
        session: "s1".into(),
        uuid: "u1".into(),
        id: None,
        tool: "Bash".into(),
        summary: "pytest".into(),
    };
    trace::append(&trace_path, &TraceEvent::now("e0001", "work", tool)).unwrap();
    let gate = TraceKind::Gate {
        gate: "G3".into(),
        passed: false,
        reasons: vec!["result.md has no claims".into()],
    };
    trace::append(&trace_path, &TraceEvent::now("e0001", "work", gate)).unwrap();

    let checks_dir = dir.path().join(".rlab/checks/e0001");
    std::fs::create_dir_all(&checks_dir).unwrap();
    let record = serde_json::to_string_pretty(&failed_record()).unwrap();
    std::fs::write(checks_dir.join("001.json"), record).unwrap();

    let report = mine_trace_weaknesses(dir.path()).unwrap();
    assert_eq!(report.cards_scanned, 1);
    assert_eq!(report.total_tool_calls, 1);
    assert_eq!(report.gate_failures.get("G3"), Some(&1));
    assert_eq!(report.checker_fails, 1);
    assert!(
        report
            .top_findings
            .iter()
            .any(|f| f.contains("[e0001 #001 blocker]") && f.contains("Test rows leaked"))
    );
    assert!(report.markdown().contains("G3"));
}

#[test]
fn unparseable_verdict_is_reported_not_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let checks_dir = dir.path().join(".rlab/checks/e0001");
    std::fs::create_dir_all(&checks_dir).unwrap();
    std::fs::write(checks_dir.join("001.json"), "{ not json").unwrap();

    let report = mine_trace_weaknesses(dir.path()).unwrap();
    assert_eq!(report.unreadable_verdicts.len(), 1);
    assert!(report.markdown().contains("Unreadable verdict files"));
}
