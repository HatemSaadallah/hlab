//! Checked claims for the write-up: every claim in the project's result files, whether it
//! still holds, as LaTeX macros or JSON. A thesis or paper then takes each number from a
//! checked claim instead of a copy that can drift from its run.
//!
//! In LaTeX, `\input{claims.tex}` once, then `\assayclaim{<card>}{<claim>}` prints the value
//! and `\assayrun{<card>}{<claim>}` the run it comes from. A claim that no longer holds
//! prints a bold "??" and a comment in the file says why.

use std::path::Path;

use serde::Serialize;

use super::claims::{self, Claim};
use crate::error::Result;
use crate::project::Project;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExportedClaim {
    pub card: String,
    pub card_title: String,
    pub claim: String,
    pub metric: String,
    pub agg: String,
    pub value: f64,
    pub tol: f64,
    pub run: Option<String>,
    /// Recomputed from the run's fingerprinted metrics within its tolerance.
    pub holds: bool,
    /// Why it does not hold.
    pub problem: Option<String>,
}

/// Every claim in the project, checked again now.
pub fn collect(root: &Path, project: &Project) -> Result<Vec<ExportedClaim>> {
    let mut exported = Vec::new();
    for card in &project.cards {
        let Some(found) = claims::read_claims(root, &card.meta.id)? else {
            continue;
        };
        for claim in found {
            let problem = claims::verify(root, &card.meta.id, &claim)?;
            exported.push(exported_claim(
                &card.meta.id,
                &card.meta.title,
                claim,
                problem,
            ));
        }
    }
    Ok(exported)
}

fn exported_claim(card: &str, title: &str, claim: Claim, problem: Option<String>) -> ExportedClaim {
    ExportedClaim {
        card: card.to_string(),
        card_title: title.to_string(),
        agg: format!("{:?}", claim.agg).to_lowercase(),
        metric: claim.metric,
        value: claim.value,
        tol: claim.tol,
        run: claim.run,
        holds: problem.is_none(),
        problem,
        claim: claim.id,
    }
}

/// The value with as many decimals as its tolerance warrants (0.001 → 3).
pub fn formatted(value: f64, tol: f64) -> String {
    let decimals = if tol > 0.0 {
        (-tol.log10()).ceil().clamp(0.0, 6.0) as usize
    } else {
        4
    };
    format!("{value:.decimals$}")
}

/// Text safe inside a LaTeX comment or macro argument.
fn tex_safe(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '%' | '\\' | '{' | '}' | '#' | '$' | '&' | '_' | '^' | '~' => ' ',
            '\n' | '\r' => ' ',
            other => other,
        })
        .collect()
}

pub fn tex(claims: &[ExportedClaim]) -> String {
    let mut lines = vec![
        "% Written by Assay from the project's checked claims; do not edit by hand.".to_string(),
        "% \\assayclaim{card}{claim} prints a value, \\assayrun{card}{claim} its run.".to_string(),
        "\\makeatletter".to_string(),
    ];
    for claim in claims {
        let key = format!("{}/{}", claim.card, claim.claim);
        lines.push(format!(
            "% {}: {} {} ({})",
            tex_safe(&claim.card_title),
            tex_safe(&claim.metric),
            claim.agg,
            if claim.holds {
                "holds".to_string()
            } else {
                format!(
                    "DOES NOT HOLD: {}",
                    tex_safe(claim.problem.as_deref().unwrap_or_default())
                )
            }
        ));
        let value = if claim.holds {
            formatted(claim.value, claim.tol)
        } else {
            "\\textbf{??}".to_string()
        };
        lines.push(format!("\\@namedef{{assay@{key}}}{{{value}}}"));
        let run = claim
            .run
            .as_deref()
            .map_or_else(|| "latest run".to_string(), tex_safe);
        lines.push(format!("\\@namedef{{assay@run@{key}}}{{{run}}}"));
    }
    lines.push("\\newcommand{\\assayclaim}[2]{\\@ifundefined{assay@#1/#2}{\\textbf{??}}{\\@nameuse{assay@#1/#2}}}".to_string());
    lines.push("\\newcommand{\\assayrun}[2]{\\@ifundefined{assay@run@#1/#2}{\\textbf{??}}{\\@nameuse{assay@run@#1/#2}}}".to_string());
    lines.push("\\makeatother".to_string());
    lines.join("\n") + "\n"
}

pub fn json(claims: &[ExportedClaim]) -> String {
    serde_json::to_string_pretty(claims).unwrap_or_else(|_| "[]".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(holds: bool) -> ExportedClaim {
        ExportedClaim {
            card: "r0011-toy".to_string(),
            card_title: "Toy runs: LPL & Hebbian_only".to_string(),
            claim: "c1".to_string(),
            metric: "probe_acc".to_string(),
            agg: "max".to_string(),
            value: 0.912_34,
            tol: 0.001,
            run: Some("r5".to_string()),
            holds,
            problem: (!holds).then(|| "run r5's metrics.jsonl changed".to_string()),
        }
    }

    #[test]
    fn values_get_the_decimals_their_tolerance_warrants() {
        assert_eq!(formatted(0.912_34, 0.001), "0.912");
        assert_eq!(formatted(12.6, 1.0), "13");
        assert_eq!(formatted(0.5, 0.0), "0.5000");
    }

    #[test]
    fn a_holding_claim_becomes_a_macro_with_its_value_and_run() {
        let text = tex(&[claim(true)]);
        assert!(
            text.contains("\\@namedef{assay@r0011-toy/c1}{0.912}"),
            "{text}"
        );
        assert!(
            text.contains("\\@namedef{assay@run@r0011-toy/c1}{r5}"),
            "{text}"
        );
        assert!(text.contains("\\newcommand{\\assayclaim}[2]"), "{text}");
        assert!(
            text.contains("% Toy runs: LPL   Hebbian only: probe"),
            "special characters are blanked: {text}"
        );
    }

    #[test]
    fn a_claim_that_no_longer_holds_prints_question_marks_and_says_why() {
        let text = tex(&[claim(false)]);
        assert!(
            text.contains("\\@namedef{assay@r0011-toy/c1}{\\textbf{??}}"),
            "{text}"
        );
        assert!(
            text.contains("DOES NOT HOLD: run r5's metrics.jsonl changed"),
            "{text}"
        );
    }
}
