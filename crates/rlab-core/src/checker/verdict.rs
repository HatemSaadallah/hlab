//! What a checker returns, and how Assay writes it down.

use crate::types::Severity;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// A finding the checker did not grade counts as major: it is never dropped.
    #[serde(default = "ungraded")]
    pub severity: Severity,
    pub file: String,
    #[serde(default)]
    pub line: Option<u32>,
    pub message: String,
    #[serde(default)]
    pub suggested_fix: String,
}

fn ungraded() -> Severity {
    Severity::Major
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    /// The checker's own call: "pass" or "fail".
    pub verdict: String,
    pub summary: String,
    #[serde(default)]
    pub findings: Vec<Finding>,
}

impl Verdict {
    /// Assay decides, not the model: a pass with a blocker or major finding is a fail.
    pub fn passed(&self) -> bool {
        self.verdict == "pass"
            && self
                .findings
                .iter()
                .all(|finding| finding.severity == Severity::Minor)
    }
}

/// One checker's result inside a check record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckerResult {
    pub checker: String,
    pub passed: bool,
    pub verdict: Verdict,
}

/// Everything about one check of a card, saved as `.rlab/checks/<card>/NNN.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckRecord {
    pub number: u32,
    pub card: String,
    pub passed: bool,
    pub results: Vec<CheckerResult>,
    /// sha256 of every file the checker reviewed, so later edits make the card stale.
    pub reviewed: std::collections::BTreeMap<String, String>,
}

impl CheckRecord {
    pub fn summary(&self) -> String {
        let findings: usize = self.results.iter().map(|r| r.verdict.findings.len()).sum();
        let word = if self.passed { "passed" } else { "failed" };
        format!("{word} with {findings} findings")
    }

    pub fn markdown(&self) -> String {
        let word = if self.passed { "PASS" } else { "FAIL" };
        let mut text = format!("# Check {:03} of {}: {word}\n", self.number, self.card);
        for result in &self.results {
            let mark = if result.passed { "pass" } else { "fail" };
            text.push_str(&format!(
                "\n## {} ({mark})\n\n{}\n",
                result.checker, result.verdict.summary
            ));
            for finding in &result.verdict.findings {
                let place = finding.line.map_or(finding.file.clone(), |line| {
                    format!("{}:{line}", finding.file)
                });
                text.push_str(&format!(
                    "\n- **{:?}** `{place}`: {}\n  Fix: {}\n",
                    finding.severity, finding.message, finding.suggested_fix
                ));
            }
        }
        text
    }
}

/// JSON Schema the checker's answer must follow (Codex `--output-schema`).
/// Every property is required and objects are closed, as structured outputs need.
pub fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["verdict", "summary", "findings"],
        "properties": {
            "verdict": { "type": "string", "enum": ["pass", "fail"] },
            "summary": { "type": "string" },
            "findings": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["severity", "file", "line", "message", "suggested_fix"],
                    "properties": {
                        "severity": { "type": "string", "enum": ["blocker", "major", "minor"] },
                        "file": { "type": "string" },
                        "line": { "type": ["integer", "null"] },
                        "message": { "type": "string" },
                        "suggested_fix": { "type": "string" }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(call: &str, severities: &[Severity]) -> Verdict {
        Verdict {
            verdict: call.to_string(),
            summary: String::new(),
            findings: severities
                .iter()
                .map(|severity| Finding {
                    severity: *severity,
                    file: "f.py".into(),
                    line: None,
                    message: "m".into(),
                    suggested_fix: "s".into(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_pass_with_a_major_finding_is_a_fail() {
        assert!(!verdict("pass", &[Severity::Major]).passed());
    }

    #[test]
    fn a_pass_with_only_minor_findings_passes() {
        assert!(verdict("pass", &[Severity::Minor]).passed());
    }

    #[test]
    fn a_fail_call_fails() {
        assert!(!verdict("fail", &[]).passed());
    }

    #[test]
    fn a_finding_without_a_severity_counts_as_major() {
        let verdict: Verdict = serde_json::from_str(
            r#"{"verdict":"pass","summary":"s","findings":[{"file":"run.sh","message":"m"}]}"#,
        )
        .unwrap();
        assert_eq!(verdict.findings[0].severity, Severity::Major);
        assert!(!verdict.passed());
    }
}
