//! Checked claims for the write-up: every claim in the project's result files, whether it
//! still holds, as LaTeX macros or JSON. A thesis or paper then takes each number from a
//! checked claim instead of a copy that can drift from its run.
//!
//! In LaTeX, `\input{claims.tex}` once, then `\assayclaim{<card>}{<claim>}` prints the value,
//! `\assayrun{<card>}{<claim>}` the run it comes from and `\assaytried{<card>}{<claim>}` how
//! many configurations and runs its card tried (the forking paths behind it). A claim that
//! no longer holds prints a bold "??" and a comment in the file says why; one the researcher
//! has not signed off goes through `\assayunsigned`, which marks it until redefined.

use std::path::Path;

use serde::Serialize;

use super::claims::{self, Claim};
use super::signoff;
use crate::error::Result;
use crate::project::Project;
use crate::runs::record;
use crate::types::{RunKind, RunState};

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
    /// The hypothesis it is evidence for.
    pub tests: Option<String>,
    /// Recomputed from the run's fingerprinted metrics within its tolerance.
    pub holds: bool,
    /// Why it does not hold.
    pub problem: Option<String>,
    /// What the card tried before this claim: every full run counts, failed ones too.
    pub tried: Tried,
    /// The researcher signed it off, as it stands now.
    pub signed: bool,
}

/// The forking paths behind a card's claims: distinct configurations and full runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Tried {
    pub configs: usize,
    pub runs: usize,
    pub failed: usize,
}

impl Tried {
    pub fn of(root: &Path, card_id: &str) -> Tried {
        let runs: Vec<_> = record::list(root, card_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|run| run.kind == RunKind::Full)
            .collect();
        let configs: std::collections::BTreeSet<_> =
            runs.iter().map(|run| run.config_hash.clone()).collect();
        let failed = runs
            .iter()
            .filter(|run| matches!(run.local_state(root), RunState::Finished(code) if code != 0))
            .count();
        Tried {
            configs: configs.len(),
            runs: runs.len(),
            failed,
        }
    }

    /// "3 configurations, 9 runs (2 failed)".
    pub fn describe(&self) -> String {
        let plural = |count: usize, word: &str| {
            format!("{count} {word}{}", if count == 1 { "" } else { "s" })
        };
        let failed = if self.failed > 0 {
            format!(" ({} failed)", self.failed)
        } else {
            String::new()
        };
        format!(
            "{}, {}{failed}",
            plural(self.configs, "configuration"),
            plural(self.runs, "run")
        )
    }
}

/// Every claim in the project, checked again now, with its sign-off.
pub fn collect(root: &Path, project: &Project) -> Result<Vec<ExportedClaim>> {
    collect_with(root, project, &crate::runs::fingerprint::personal_key()?)
}

/// [`collect`], checking sign-offs against `key`.
pub fn collect_with(root: &Path, project: &Project, key: &[u8]) -> Result<Vec<ExportedClaim>> {
    let signoffs = signoff::load(root)?;
    let mut exported = Vec::new();
    for card in &project.cards {
        let Some(found) = claims::read_claims(root, &card.meta.id)? else {
            continue;
        };
        let tried = Tried::of(root, &card.meta.id);
        for claim in found {
            let problem = claims::verify(root, &card.meta.id, &claim)?;
            let mut claim = exported_claim(&card.meta.id, &card.meta.title, claim, problem);
            claim.tried = tried;
            claim.signed = signoff::is_signed(&signoffs, &claim, key);
            exported.push(claim);
        }
    }
    Ok(exported)
}

/// A claim as exported, before its forking paths and sign-off are filled in.
pub fn exported_claim(
    card: &str,
    title: &str,
    claim: Claim,
    problem: Option<String>,
) -> ExportedClaim {
    ExportedClaim {
        card: card.to_string(),
        card_title: title.to_string(),
        agg: format!("{:?}", claim.agg).to_lowercase(),
        metric: claim.metric,
        value: claim.value,
        tol: claim.tol,
        run: claim.run,
        tests: claim.tests,
        holds: problem.is_none(),
        problem,
        claim: claim.id,
        tried: Tried::default(),
        signed: false,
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
        lines.push(format!(
            "% Tried: {}; {}",
            claim.tried.describe(),
            if claim.signed {
                "signed off"
            } else {
                "not signed off yet"
            }
        ));
        let value = match (claim.holds, claim.signed) {
            (false, _) => "\\textbf{??}".to_string(),
            (true, true) => formatted(claim.value, claim.tol),
            (true, false) => format!("\\assayunsigned{{{}}}", formatted(claim.value, claim.tol)),
        };
        lines.push(format!("\\@namedef{{assay@{key}}}{{{value}}}"));
        let run = claim
            .run
            .as_deref()
            .map_or_else(|| "latest run".to_string(), tex_safe);
        lines.push(format!("\\@namedef{{assay@run@{key}}}{{{run}}}"));
        lines.push(format!(
            "\\@namedef{{assay@tried@{key}}}{{{}}}",
            claim.tried.describe()
        ));
    }
    lines.push("\\newcommand{\\assayclaim}[2]{\\@ifundefined{assay@#1/#2}{\\textbf{??}}{\\@nameuse{assay@#1/#2}}}".to_string());
    lines.push("\\newcommand{\\assayrun}[2]{\\@ifundefined{assay@run@#1/#2}{\\textbf{??}}{\\@nameuse{assay@run@#1/#2}}}".to_string());
    lines.push("\\newcommand{\\assaytried}[2]{\\@ifundefined{assay@tried@#1/#2}{\\textbf{??}}{\\@nameuse{assay@tried@#1/#2}}}".to_string());
    lines.push(
        "% A value the researcher has not signed off; redefine to change how it looks.".to_string(),
    );
    lines
        .push("\\providecommand{\\assayunsigned}[1]{#1\\textsuperscript{\\,unsigned}}".to_string());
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
            tests: None,
            holds,
            problem: (!holds).then(|| "run r5's metrics.jsonl changed".to_string()),
            tried: Tried {
                configs: 3,
                runs: 9,
                failed: 2,
            },
            signed: true,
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

    #[test]
    fn an_unsigned_claim_is_marked_in_the_write_up() {
        let mut unsigned = claim(true);
        unsigned.signed = false;
        let text = tex(&[unsigned]);
        assert!(
            text.contains("\\@namedef{assay@r0011-toy/c1}{\\assayunsigned{0.912}}"),
            "{text}"
        );
        assert!(text.contains("\\providecommand{\\assayunsigned}"), "{text}");
    }

    #[test]
    fn the_forking_paths_behind_a_claim_are_printed() {
        let text = tex(&[claim(true)]);
        assert!(
            text.contains(
                "\\@namedef{assay@tried@r0011-toy/c1}{3 configurations, 9 runs (2 failed)}"
            ),
            "{text}"
        );
        let one = Tried {
            configs: 1,
            runs: 1,
            failed: 0,
        };
        assert_eq!(one.describe(), "1 configuration, 1 run");
    }
}
