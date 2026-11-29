//! One experiment (a substep with results or runs) as the Findings tab shows it: its plan
//! review, what it tried, its check and second analysis, and the evidence behind each
//! claim.

use std::path::Path;

use rlab_app::second_opinions::AnalysisState;
use rlab_core::checker::plan_review::{self, PlanOutcome, PlanReview};
use rlab_core::checker::second_analyst::{self, SecondOpinion};
use rlab_core::checker::verdict::CheckRecord;
use rlab_core::runs::fingerprint::{self, Verdict as Seal};
use rlab_core::runs::record::{self, RunRecord};
use rlab_core::runs::runner;
use rlab_core::types::{RunKind, Severity, Status};
use rlab_core::workflow::claims::{self, Claim, Verdict};
use rlab_core::workflow::claims_export::{self, Tried};
use rlab_core::workflow::signoff::{self, SignOff};

use super::view::{
    CheckSummary, ClaimView, ExperimentView, PlanOutcomeKind, PlanReviewView, RunFiles,
    SecondSummary, SecondValue, SignOffView, TriedView, VerdictKind,
};

/// A card as the Findings tab needs it from the workspace.
#[derive(Debug, Clone)]
pub struct CardInfo {
    pub id: String,
    pub title: String,
    pub status: Status,
    pub analysis: Option<AnalysisState>,
}

/// What an experiment holds besides its view: the verdicts by hypothesis.
pub struct Experiment {
    pub view: ExperimentView,
    pub verdicts: Vec<(String, VerdictKind)>,
    pub second_verdicts: Vec<(String, VerdictKind, String)>,
}

pub fn kind(verdict: Verdict) -> VerdictKind {
    match verdict {
        Verdict::Supported => VerdictKind::Supported,
        Verdict::Refuted => VerdictKind::Refuted,
        Verdict::Inconclusive => VerdictKind::Inconclusive,
    }
}

fn status_label(status: Status) -> &'static str {
    match status {
        Status::Plan => "Not started",
        Status::Implement => "In progress",
        Status::Check => "Being checked",
        Status::Done => "Done",
        Status::Stale => "Out of date",
        Status::Blocked => "Blocked",
        Status::NeedsYou => "Needs you",
        Status::Abandoned => "Abandoned",
    }
}

/// The card as an experiment, or `None` when it has no results, runs or plan review.
pub fn experiment(
    root: &Path,
    card: &CardInfo,
    signoffs: &[SignOff],
    key: &[u8],
    plan_required: bool,
) -> Option<Experiment> {
    let (found, problem) = match claims::read_claims(root, &card.id) {
        Ok(found) => (found, None),
        Err(error) => (Some(Vec::new()), Some(error.to_string())),
    };
    let runs = record::list(root, &card.id).unwrap_or_default();
    let plan = plan_review::latest(root, &card.id).ok().flatten();
    if found.is_none() && runs.is_empty() && plan.is_none() {
        return None;
    }
    let found = found.unwrap_or_default();
    let second = second_analyst::latest(root, &card.id).ok().flatten();
    let tried = Tried::of(root, &card.id);
    let verdicts: Vec<(String, VerdictKind)> = claims::read_verdicts(root, &card.id)
        .unwrap_or_default()
        .into_iter()
        .map(|(id, verdict)| (id, kind(verdict)))
        .collect();
    let mut tests: Vec<String> = found
        .iter()
        .filter_map(|claim| claim.tests.clone())
        .collect();
    tests.extend(verdicts.iter().map(|(id, _)| id.clone()));
    tests.dedup();
    let claim_views = found
        .into_iter()
        .map(|claim| claim_view(root, card, claim, &runs, second.as_ref(), signoffs, key))
        .collect();
    let second_verdicts = second
        .as_ref()
        .map(|opinion| {
            opinion
                .verdicts
                .iter()
                .map(|verdict| {
                    (
                        verdict.id.clone(),
                        kind(verdict.verdict),
                        verdict.why.clone(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let (second_running, second_error) = match &card.analysis {
        Some(AnalysisState::Running) => (true, None),
        Some(AnalysisState::Failed(reason)) => (false, Some(reason.clone())),
        None => (false, None),
    };
    let view = ExperimentView {
        card_id: card.id.clone(),
        title: card.title.clone(),
        status: status_label(card.status).to_string(),
        plan: plan.map(|review| plan_view(root, &card.id, review)),
        plan_required,
        tried: tried_view(tried),
        check: rlab_core::checker::latest_record(root, &card.id)
            .ok()
            .flatten()
            .map(|record| check_summary(&record)),
        second: second.as_ref().map(second_summary),
        second_running,
        second_error,
        tests,
        claims: claim_views,
        problem,
    };
    Some(Experiment {
        view,
        verdicts,
        second_verdicts,
    })
}

fn plan_view(root: &Path, card_id: &str, review: PlanReview) -> PlanReviewView {
    let findings = review
        .blocking()
        .iter()
        .map(|finding| {
            format!(
                "{:?} · {}: {}",
                finding.severity, finding.file, finding.message
            )
        })
        .collect();
    PlanReviewView {
        number: review.number,
        outcome: match review.outcome {
            PlanOutcome::Passed => PlanOutcomeKind::Passed,
            PlanOutcome::Failed => PlanOutcomeKind::Failed,
            PlanOutcome::Unavailable => PlanOutcomeKind::Unavailable,
        },
        findings,
        current: review.config_hash == runner::config_hash(root, card_id),
        path: format!(".rlab/checks/{card_id}/plan/{:03}.md", review.number),
    }
}

fn tried_view(tried: Tried) -> TriedView {
    TriedView {
        configs: tried.configs as u32,
        runs: tried.runs as u32,
        failed: tried.failed as u32,
        text: tried.describe(),
    }
}

fn check_summary(record: &CheckRecord) -> CheckSummary {
    let names: Vec<&str> = record
        .results
        .iter()
        .map(|result| result.checker.as_str())
        .collect();
    let findings = record
        .results
        .iter()
        .flat_map(|result| &result.verdict.findings);
    let (mut serious, mut minor) = (0, 0);
    for finding in findings {
        if finding.severity == Severity::Minor {
            minor += 1;
        } else {
            serious += 1;
        }
    }
    let notes = match (serious, minor) {
        (0, 0) => "no findings".to_string(),
        (0, minor) => format!("{minor} minor note{}", if minor == 1 { "" } else { "s" }),
        (serious, _) => format!(
            "{serious} finding{} to fix",
            if serious == 1 { "" } else { "s" }
        ),
    };
    CheckSummary {
        number: record.number,
        passed: record.passed,
        detail: format!("{} · {notes}", names.join(", ")),
    }
}

fn second_summary(opinion: &SecondOpinion) -> SecondSummary {
    SecondSummary {
        number: opinion.number,
        analyst: opinion.analyst.clone(),
        agreeing: opinion.agreeing() as u32,
        claims: opinion.claims.len() as u32,
        conclusion: opinion.conclusion.clone(),
    }
}

/// The run a claim cites, or the card's latest full run when it names none.
fn cited_run<'a>(runs: &'a [RunRecord], claim: &Claim) -> Option<&'a RunRecord> {
    match &claim.run {
        Some(name) => runs.iter().find(|run| &run.run == name),
        None => runs.iter().rev().find(|run| run.kind == RunKind::Full),
    }
}

fn claim_view(
    root: &Path,
    card: &CardInfo,
    claim: Claim,
    runs: &[RunRecord],
    second: Option<&SecondOpinion>,
    signoffs: &[SignOff],
    key: &[u8],
) -> ClaimView {
    let files = match cited_run(runs, &claim).map(|run| fingerprint::verify(root, run)) {
        None => RunFiles::NoRun,
        Some(Ok(Seal::Intact)) => RunFiles::Unchanged,
        Some(Ok(Seal::Missing)) => RunFiles::NotSealed,
        Some(Ok(Seal::Changed(_)) | Err(_)) => RunFiles::Changed,
    };
    let problem =
        claims::verify(root, &card.id, &claim).unwrap_or_else(|error| Some(error.to_string()));
    let second = second
        .and_then(|opinion| {
            opinion
                .claims
                .iter()
                .find(|compared| compared.id == claim.id)
        })
        .map(|compared| SecondValue {
            value: compared
                .second
                .map(|value| claims_export::formatted(value, claim.tol)),
            agrees: compared.agrees,
            runs: compared.second_runs.clone(),
            how: compared.how.clone(),
        });
    let exported = claims_export::exported_claim(&card.id, &card.title, claim, problem);
    let signed = signoffs
        .iter()
        .find(|signoff| signoff.card == card.id && signoff.claim == exported.claim)
        .filter(|_| signoff::is_signed(signoffs, &exported, key))
        .map(|signoff| SignOffView {
            signed_ms: signoff.signed_ms as f64,
            note: signoff.note.clone(),
        });
    ClaimView {
        card_id: card.id.clone(),
        measure: format!("{} · {}", exported.metric, exported.agg),
        value: claims_export::formatted(exported.value, exported.tol),
        tolerance: claims_export::formatted(exported.tol, exported.tol),
        macro_text: format!("\\assayclaim{{{}}}{{{}}}", card.id, exported.claim),
        id: exported.claim,
        run: exported.run,
        tests: exported.tests,
        holds: exported.holds,
        problem: exported.problem,
        files,
        second,
        signed,
    }
}
