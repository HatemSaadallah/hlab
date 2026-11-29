//! Reviews around results: the plan before a full run, the researcher's sign-off on
//! claims, and a second analyst's independent analysis.

use std::fmt::Write as _;
use std::path::Path;

use rlab_core::checker::plan_review::{self, PlanOutcome};
use rlab_core::checker::second_analyst;
use rlab_core::skills::SkillHomes;
use rlab_core::workflow::{claims_export, signoff};

use crate::research::Outcome;

fn text<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

pub fn review_plan(root: &Path, card: &str) -> Outcome {
    let review = plan_review::review(root, card, &SkillHomes::from_env()).map_err(text)?;
    let mut out = format!(
        "{} (research/checks/{card}/plan/{:03}.md).",
        review.summary(),
        review.number
    );
    match review.outcome {
        PlanOutcome::Passed => out.push_str(" The full run can start."),
        PlanOutcome::Unavailable => {
            out.push_str(" No checker could answer, so the full run may start without it:");
            for error in &review.errors {
                let _ = write!(out, "\n- {error}");
            }
        }
        PlanOutcome::Failed => {
            out.push_str(" Fix these, then review again:");
            for finding in review.blocking() {
                let _ = write!(
                    out,
                    "\n- {:?} {}: {}",
                    finding.severity, finding.file, finding.message
                );
            }
        }
    }
    Ok(out)
}

/// Sign off a claim. Only the researcher may: agents run with `RLAB_CARD` set.
pub fn sign(root: &Path, card: &str, claim: &str, note: Option<&str>) -> Outcome {
    if std::env::var_os("RLAB_CARD").is_some() {
        return Err("only the researcher signs claims off, not an agent".to_string());
    }
    let project = rlab_core::project::Project::load(root).map_err(text)?;
    let claims = claims_export::collect(root, &project).map_err(text)?;
    let found = claims
        .iter()
        .find(|found| found.card == card && found.claim == claim)
        .ok_or_else(|| format!("{card} has no claim `{claim}`"))?;
    signoff::sign(root, found, note).map_err(text)?;
    Ok(format!(
        "Signed off {card}/{claim} = {} ({}).",
        claims_export::formatted(found.value, found.tol),
        found.tried.describe()
    ))
}

pub fn withdraw(root: &Path, card: &str, claim: &str) -> Outcome {
    if std::env::var_os("RLAB_CARD").is_some() {
        return Err("only the researcher changes sign-offs, not an agent".to_string());
    }
    signoff::withdraw(root, card, claim).map_err(text)?;
    Ok(format!("{card}/{claim} is no longer signed off."))
}

pub fn second_opinion(root: &Path, card: &str, analyst: Option<&str>) -> Outcome {
    let opinion =
        second_analyst::analyse(root, card, analyst, &SkillHomes::from_env()).map_err(text)?;
    let mut out = format!("{}.", opinion.summary());
    for claim in &opinion.claims {
        let second = claim.second.map_or_else(
            || "could not compute".to_string(),
            |value| format!("{value}"),
        );
        let word = if claim.agrees { "agrees" } else { "DIFFERS" };
        let _ = write!(
            out,
            "\n- {}: {} vs {second} ({word}); {}",
            claim.id, claim.first, claim.how
        );
    }
    let _ = write!(out, "\n{}", opinion.conclusion);
    Ok(out)
}
