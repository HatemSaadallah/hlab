//! What the Findings tab shows: each hypothesis, the experiments testing it, and the
//! evidence behind every claim.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum VerdictKind {
    Supported,
    Refuted,
    Inconclusive,
}

/// Where a hypothesis stands overall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Standing {
    Supported,
    Refuted,
    Inconclusive,
    /// Cards that test it disagree.
    Mixed,
    /// An experiment tests it but has no verdict yet.
    InProgress,
    /// No experiment names it yet.
    NotTested,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CardVerdict {
    pub card_id: String,
    pub verdict: VerdictKind,
    /// The second analyst's reason; empty for the agent's own verdict.
    pub why: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum PlanOutcomeKind {
    Passed,
    Failed,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanReviewView {
    pub number: u32,
    pub outcome: PlanOutcomeKind,
    /// The blocking findings of a failed review, as "Major · config.yaml: …".
    pub findings: Vec<String>,
    /// Whether it reviewed the config and run script as they are now.
    pub current: bool,
    /// `.hlab/checks/<card>/plan/NNN.md`.
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TriedView {
    pub configs: u32,
    pub runs: u32,
    pub failed: u32,
    /// "3 configurations, 9 runs (2 failed)".
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckSummary {
    pub number: u32,
    pub passed: bool,
    /// "Codex · 1 minor note".
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecondSummary {
    pub number: u32,
    pub analyst: String,
    pub agreeing: u32,
    pub claims: u32,
    pub conclusion: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentView {
    pub card_id: String,
    pub title: String,
    /// "In progress", "Being checked", "Done".
    pub status: String,
    pub plan: Option<PlanReviewView>,
    /// Whether full runs need a passing plan review in this project.
    pub plan_required: bool,
    pub tried: TriedView,
    pub check: Option<CheckSummary>,
    pub second: Option<SecondSummary>,
    pub second_running: bool,
    /// Why the last second analysis could not run.
    pub second_error: Option<String>,
    /// The hypotheses its claims or verdicts name.
    pub tests: Vec<String>,
    pub claims: Vec<ClaimView>,
    /// Why its result.md could not be read.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum RunFiles {
    Unchanged,
    Changed,
    /// The run has not been seen finished, so nothing is sealed yet.
    NotSealed,
    /// No run backs the claim.
    NoRun,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecondValue {
    pub value: Option<String>,
    pub agrees: bool,
    pub runs: Vec<String>,
    pub how: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SignOffView {
    /// Unix milliseconds, as a number the UI formats.
    pub signed_ms: f64,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ClaimView {
    pub card_id: String,
    pub id: String,
    /// "probe_acc · last".
    pub measure: String,
    pub value: String,
    pub tolerance: String,
    pub run: Option<String>,
    pub tests: Option<String>,
    pub holds: bool,
    pub problem: Option<String>,
    pub files: RunFiles,
    pub second: Option<SecondValue>,
    pub signed: Option<SignOffView>,
    /// The LaTeX that prints it.
    pub macro_text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HypothesisView {
    pub id: String,
    pub statement: String,
    pub supported_if: Option<String>,
    pub falsified_if: Option<String>,
    pub note: Option<String>,
    pub source: String,
    pub standing: Standing,
    pub verdicts: Vec<CardVerdict>,
    pub second_verdicts: Vec<CardVerdict>,
    /// The cards testing it, in the order of the workflow.
    pub cards: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FindingsSummary {
    pub hypotheses: u32,
    pub supported: u32,
    pub refuted: u32,
    pub open: u32,
    pub claims: u32,
    pub holding: u32,
    pub signed: u32,
    pub compared: u32,
    pub agreeing: u32,
    pub plans_passed: u32,
    pub plans_failed: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FindingsView {
    pub has_project: bool,
    pub summary: FindingsSummary,
    pub hypotheses: Vec<HypothesisView>,
    pub experiments: Vec<ExperimentView>,
    /// Where the project's hypotheses were read from.
    pub sources: Vec<String>,
}
