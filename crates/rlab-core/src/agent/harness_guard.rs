//! Protected admission guardrails and raw-trace weakness mining for offline harness
//! optimization (*Self-Harness* / *Meta-Harness*).
//!
//! This file is part of the protected mechanism layer: candidate harness diffs may never
//! modify it, and `check_diff_allowlist` rejects any diff touching protected files.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::checker::verdict::CheckRecord;
use crate::error::{Error, Result};
use crate::project::trace::{self, TraceKind};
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

fn is_mutable_path(path: &str) -> bool {
    let normalized = path.trim().trim_start_matches("./");
    if normalized.is_empty() || normalized.contains("..") {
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
/// unboundedly.
pub fn check_prompt_parsimony(
    baseline_bytes: usize,
    candidate_bytes: usize,
    max_growth_ratio: f64,
) -> std::result::Result<(), String> {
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
        if !self.gate_failures.is_empty() {
            lines.push(String::new());
            lines.push("## Gate failures".to_string());
            for (gate, count) in &self.gate_failures {
                lines.push(format!("- `{gate}`: {count}"));
            }
        }
        if !self.gate_failure_reasons.is_empty() {
            lines.push(String::new());
            lines.push("## Raw gate failure reasons".to_string());
            for reason in self.gate_failure_reasons.iter().take(20) {
                lines.push(format!("- {reason}"));
            }
        }
        if !self.top_findings.is_empty() {
            lines.push(String::new());
            lines.push("## Blocker & major checker findings".to_string());
            for finding in self.top_findings.iter().take(20) {
                lines.push(format!("- {finding}"));
            }
        }
        lines.join("\n")
    }
}

/// Scan `research/traces/*.jsonl` and `research/checks/*/*.json` in `root` to cluster
/// recurring process failures without compressing away raw failure reasons.
pub fn mine_trace_weaknesses(root: &Path) -> Result<WeaknessReport> {
    let mut report = WeaknessReport::default();
    let traces_dir = crate::project::layout::traces_dir(root);
    if traces_dir.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(&traces_dir)
            .map_err(Error::io(&traces_dir))?
            .filter_map(std::result::Result::ok)
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "jsonl"))
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            report.cards_scanned += 1;
            let events = trace::read(&entry.path())?;
            for event in events {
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
        }
    }
    let checks_dir = crate::project::layout::checks_dir(root);
    if checks_dir.is_dir() {
        let mut card_dirs: Vec<_> = std::fs::read_dir(&checks_dir)
            .map_err(Error::io(&checks_dir))?
            .filter_map(std::result::Result::ok)
            .filter(|e| e.path().is_dir())
            .collect();
        card_dirs.sort_by_key(|e| e.file_name());
        for card_dir in card_dirs {
            let mut verdict_files: Vec<_> = std::fs::read_dir(card_dir.path())
                .map_err(Error::io(card_dir.path()))?
                .filter_map(std::result::Result::ok)
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
                .collect();
            verdict_files.sort_by_key(|e| e.file_name());
            for file in verdict_files {
                let text = std::fs::read_to_string(file.path()).map_err(Error::io(file.path()))?;
                let Ok(record) = serde_json::from_str::<CheckRecord>(&text) else {
                    continue;
                };
                if record.passed {
                    report.checker_passes += 1;
                } else {
                    report.checker_fails += 1;
                }
                for result in record.results {
                    for finding in result.verdict.findings {
                        if finding.severity == Severity::Minor {
                            continue;
                        }
                        let place = finding.line.map_or(finding.file.clone(), |line| {
                            format!("{}:{line}", finding.file)
                        });
                        report.top_findings.push(format!(
                            "[{} #{:03} {:?}] `{place}`: {}",
                            record.card, record.number, finding.severity, finding.message
                        ));
                    }
                }
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checker::verdict::{CheckRecord, CheckerResult, Finding, Verdict};
    use crate::project::trace::{self, TraceEvent, TraceKind};
    use crate::types::Severity;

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
    fn parsimony_gate_rejects_prompt_bloat_above_budget() {
        assert!(check_prompt_parsimony(1000, 1150, MAX_PROMPT_GROWTH_RATIO).is_ok());
        assert!(check_prompt_parsimony(1000, 900, MAX_PROMPT_GROWTH_RATIO).is_ok());
        let err = check_prompt_parsimony(1000, 1200, MAX_PROMPT_GROWTH_RATIO).unwrap_err();
        assert!(err.contains("20.0%"), "{err}");
    }

    #[test]
    fn trace_miner_aggregates_gate_failures_and_checker_findings() {
        let dir = tempfile::tempdir().unwrap();
        let trace_path = dir.path().join(".rlab/traces/e0001.jsonl");
        trace::append(
            &trace_path,
            &TraceEvent::now(
                "e0001",
                "work",
                TraceKind::ToolCall {
                    session: "s1".into(),
                    uuid: "u1".into(),
                    tool: "Bash".into(),
                    summary: "pytest".into(),
                },
            ),
        )
        .unwrap();
        trace::append(
            &trace_path,
            &TraceEvent::now(
                "e0001",
                "work",
                TraceKind::Gate {
                    gate: "G3".into(),
                    passed: false,
                    reasons: vec!["result.md has no claims".into()],
                },
            ),
        )
        .unwrap();

        let checks_dir = dir.path().join(".rlab/checks/e0001");
        std::fs::create_dir_all(&checks_dir).unwrap();
        let record = CheckRecord {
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
        };
        std::fs::write(
            checks_dir.join("001.json"),
            serde_json::to_string_pretty(&record).unwrap(),
        )
        .unwrap();

        let report = mine_trace_weaknesses(dir.path()).unwrap();
        assert_eq!(report.cards_scanned, 1);
        assert_eq!(report.total_tool_calls, 1);
        assert_eq!(report.gate_failures.get("G3"), Some(&1));
        assert_eq!(report.checker_fails, 1);
        assert!(report
            .top_findings
            .iter()
            .any(|f| f.contains("Test rows leaked")));
        assert!(report.markdown().contains("G3"));
    }
}
