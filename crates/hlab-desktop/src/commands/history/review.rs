//! The Review tab: the card's gates, whether the independent check is running or can be
//! started, and the latest verdict with every checker's findings.

use std::path::Path;

use hlab_app::workspace::Workspace;
use hlab_core::checker::verdict::{CheckRecord, CheckerResult, Finding};
use hlab_core::types::{Gate, GateState, Severity, Status};
use serde::Serialize;

use super::events::gate_meaning;
use super::text::count;
use crate::commands::shell::CardStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum GateStatus {
    Pending,
    Passed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GateRow {
    pub id: String,
    /// "Run finished with its metrics".
    pub title: String,
    /// What passing it means.
    pub meaning: String,
    pub status: GateStatus,
    /// "Failed at check #2", "Failed on attempt 3": only for a failed gate.
    pub failure: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum FindingSeverity {
    Blocker,
    Major,
    Minor,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FindingView {
    pub severity: FindingSeverity,
    pub file: String,
    pub line: Option<u32>,
    pub message: String,
    pub fix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCheckerView {
    pub checker: String,
    pub passed: bool,
    pub summary: String,
    pub findings: Vec<FindingView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct VerdictView {
    pub number: u32,
    pub passed: bool,
    /// "Independent check #1 failed — 2 findings".
    pub title: String,
    pub checkers: Vec<ReviewCheckerView>,
    pub blockers: u32,
    pub majors: u32,
    pub minors: u32,
    /// Files the check reviewed.
    pub reviewed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    /// `None` when no card is selected.
    pub card_id: Option<String>,
    pub card_title: String,
    pub status: Option<CardStatus>,
    pub gates: Vec<GateRow>,
    pub checking: bool,
    /// The card waits for its independent check and none is running.
    pub can_start: bool,
    pub last_error: Option<String>,
    pub verdict: Option<VerdictView>,
    pub verdict_error: Option<String>,
}

/// "codex" → "Codex": checker names are config keys.
pub fn checker_name(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// What the researcher calls each gate; hlab-core's titles ("Lint", "Spec") are its own.
pub fn gate_title(gate: Gate) -> &'static str {
    match gate {
        Gate::G0 => "Starting files ready",
        Gate::G1 => "Plan frozen before the run",
        Gate::G2 => "Run finished with its metrics",
        Gate::G3 => "Results recompute",
        Gate::G4 => "Independent check",
        Gate::G5 => "Reproduced",
    }
}

/// A failed gate's number is the checker's verdict for the independent check, and the
/// attempt for every other gate.
fn failure(gate: Gate, number: u32) -> String {
    match gate {
        Gate::G4 => format!("Failed at check #{number}"),
        Gate::G0 | Gate::G1 | Gate::G2 | Gate::G3 | Gate::G5 => {
            format!("Failed on attempt {number}")
        }
    }
}

fn gate_row(gate: Gate, state: &GateState) -> GateRow {
    let (status, failure) = match state {
        GateState::Pending => (GateStatus::Pending, None),
        GateState::Pass => (GateStatus::Passed, None),
        GateState::Fail(number) => (GateStatus::Failed, Some(failure(gate, *number))),
        GateState::Skipped => (GateStatus::Skipped, None),
    };
    GateRow {
        id: gate.id().to_string(),
        title: gate_title(gate).to_string(),
        meaning: gate_meaning(gate).to_string(),
        status,
        failure,
    }
}

fn severity(severity: Severity) -> FindingSeverity {
    match severity {
        Severity::Blocker => FindingSeverity::Blocker,
        Severity::Major => FindingSeverity::Major,
        Severity::Minor => FindingSeverity::Minor,
    }
}

fn finding(finding: &Finding) -> FindingView {
    FindingView {
        severity: severity(finding.severity),
        file: finding.file.clone(),
        line: finding.line,
        message: finding.message.clone(),
        fix: Some(finding.suggested_fix.trim().to_string()).filter(|fix| !fix.is_empty()),
    }
}

fn checker(result: &CheckerResult) -> ReviewCheckerView {
    let mut findings: Vec<FindingView> = result.verdict.findings.iter().map(finding).collect();
    findings.sort_by_key(|finding| finding.severity as u8);
    ReviewCheckerView {
        checker: checker_name(&result.checker),
        passed: result.passed,
        summary: result.verdict.summary.clone(),
        findings,
    }
}

pub fn verdict_of(record: &CheckRecord) -> VerdictView {
    let checkers: Vec<ReviewCheckerView> = record.results.iter().map(checker).collect();
    let all = || checkers.iter().flat_map(|checker| &checker.findings);
    let tally = |wanted| all().filter(|finding| finding.severity == wanted).count() as u32;
    let findings = all().count();
    let outcome = if record.passed { "passed" } else { "failed" };
    let mut title = format!("Independent check #{} {outcome}", record.number);
    if findings > 0 || !record.passed {
        title.push_str(&format!(" — {}", count(findings, "finding", "findings")));
    }
    VerdictView {
        number: record.number,
        passed: record.passed,
        title,
        blockers: tally(FindingSeverity::Blocker),
        majors: tally(FindingSeverity::Major),
        minors: tally(FindingSeverity::Minor),
        checkers,
        reviewed: record.reviewed.keys().cloned().collect(),
    }
}

/// What the engine thread knows; the verdict is read from disk afterwards.
pub fn review_state(workspace: &Workspace, card_id: &str) -> Result<ReviewView, String> {
    let card = workspace
        .project
        .as_ref()
        .and_then(|project| project.card(card_id))
        .ok_or_else(|| format!("There is no card {card_id} in this project"))?;
    let checking = workspace.checks.is_running(card_id);
    Ok(ReviewView {
        card_id: Some(card_id.to_string()),
        card_title: card.meta.title.clone(),
        status: Some(card.meta.status.into()),
        gates: card
            .meta
            .gates
            .iter()
            .map(|(gate, state)| gate_row(*gate, state))
            .collect(),
        checking,
        can_start: !checking && card.meta.status == Status::Check,
        last_error: workspace.checks.last_error.get(card_id).cloned(),
        verdict: None,
        verdict_error: None,
    })
}

pub fn with_verdict(mut view: ReviewView, root: &Path) -> ReviewView {
    let Some(card_id) = view.card_id.as_deref() else {
        return view;
    };
    match hlab_core::checker::latest_record(root, card_id) {
        Ok(record) => view.verdict = record.as_ref().map(verdict_of),
        Err(err) => view.verdict_error = Some(format!("The latest check could not be read: {err}")),
    }
    view
}

pub fn no_card() -> ReviewView {
    ReviewView {
        card_id: None,
        card_title: String::new(),
        status: None,
        gates: Vec::new(),
        checking: false,
        can_start: false,
        last_error: None,
        verdict: None,
        verdict_error: None,
    }
}
