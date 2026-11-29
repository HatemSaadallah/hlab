//! A second, independent analysis of a card's results.
//!
//! Different models and analysts given the same data reach different effect sizes, so a
//! number one agent produced says little about how much it depends on that agent. A
//! second analyst on another backend reads the hypothesis, the plan and the raw run
//! outputs, but not the first analysis, chooses runs and computes each claimed quantity
//! itself. Each claim is then compared within its tolerance. Kept in
//! `.rlab/checks/<card>/second/NNN.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::config::{CheckerConfig, ProjectChecks};
use super::{backends, checks_dir, next_number, skill_flags};
use crate::error::{Error, Result};
use crate::runs::record;
use crate::workflow::claims::{self, Claim, Verdict};
use crate::workflow::hypotheses::{self, Hypothesis};

/// What the second analyst answers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Answer {
    claims: Vec<AnsweredClaim>,
    verdicts: Vec<AnalystVerdict>,
    conclusion: String,
}

/// The second analyst's verdict on one hypothesis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalystVerdict {
    /// The hypothesis id, or `card` for a card that names none.
    pub id: String,
    pub verdict: Verdict,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct AnsweredClaim {
    id: String,
    value: Option<f64>,
    runs: Vec<String>,
    how: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClaimComparison {
    pub id: String,
    pub metric: String,
    /// The card's claimed value.
    pub first: f64,
    /// The second analyst's, if it could compute one.
    pub second: Option<f64>,
    pub tol: f64,
    pub agrees: bool,
    pub first_run: Option<String>,
    pub second_runs: Vec<String>,
    /// How the second analyst chose runs and aggregated.
    pub how: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondOpinion {
    pub number: u32,
    pub card: String,
    /// The checker that gave it, and its backend.
    pub analyst: String,
    pub claims: Vec<ClaimComparison>,
    pub verdicts: Vec<AnalystVerdict>,
    pub conclusion: String,
    pub analysed_ms: u64,
}

impl SecondOpinion {
    pub fn agreeing(&self) -> usize {
        self.claims.iter().filter(|claim| claim.agrees).count()
    }

    pub fn summary(&self) -> String {
        let verdicts: Vec<String> = self
            .verdicts
            .iter()
            .map(|verdict| format!("{} {:?}", verdict.id, verdict.verdict).to_lowercase())
            .collect();
        format!(
            "Second analysis {:03} by {}: {} of {} claims agree; {}",
            self.number,
            self.analyst,
            self.agreeing(),
            self.claims.len(),
            if verdicts.is_empty() {
                "no verdict".to_string()
            } else {
                verdicts.join(", ")
            }
        )
    }
}

pub fn second_dir(root: &Path, card_id: &str) -> PathBuf {
    checks_dir(root, card_id).join("second")
}

/// The JSON Schema the analyst's answer follows (closed objects, every field required).
pub fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["claims", "verdicts", "conclusion"],
        "properties": {
            "claims": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["id", "value", "runs", "how"],
                    "properties": {
                        "id": {"type": "string"},
                        "value": {"type": ["number", "null"]},
                        "runs": {"type": "array", "items": {"type": "string"}},
                        "how": {"type": "string"}
                    }
                }
            },
            "verdicts": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["id", "verdict", "why"],
                    "properties": {
                        "id": {"type": "string"},
                        "verdict": {"type": "string", "enum": ["supported", "refuted", "inconclusive"]},
                        "why": {"type": "string"}
                    }
                }
            },
            "conclusion": {"type": "string"}
        }
    })
}

/// Ask `analyst` (a configured checker, or the first one) for a second analysis.
pub fn analyse(
    root: &Path,
    card_id: &str,
    analyst: Option<&str>,
    homes: &crate::skills::SkillHomes,
) -> Result<SecondOpinion> {
    let found = claims::read_claims(root, card_id)?.unwrap_or_default();
    if found.is_empty() {
        return Err(Error::Config(format!(
            "{card_id} has no claims in its result.md to compare"
        )));
    }
    let checks = ProjectChecks::load(root)?;
    let (name, config) = chosen(&checks, analyst)?;
    let dir = second_dir(root, card_id);
    let number = next_number(&dir)?;
    let work_dir = crate::project::layout::check_work_dir(root)
        .join(card_id)
        .join(format!("second-{number:03}"));
    let tested = tested_hypotheses(root, card_id, &found)?;
    let files =
        backends::CheckFiles::write_with(&work_dir, &prompt(card_id, &found, &tested), &schema())?;
    let skills = skill_flags::checker_skills(root, &checks, homes)?;
    let text = backends::run_answer(&name, &config, root, card_id, &files, &skills)?;
    let answer: Answer = serde_json::from_str(text.trim()).map_err(|err| Error::Checker {
        name: name.clone(),
        reason: format!("answer is not valid JSON: {err}"),
    })?;
    let opinion = SecondOpinion {
        number,
        card: card_id.to_string(),
        analyst: format!("{name} ({})", super::config::backend_label(config.backend)),
        claims: compare(&found, &answer.claims),
        verdicts: answer.verdicts,
        conclusion: answer.conclusion,
        analysed_ms: record::now_ms(),
    };
    save(root, &opinion)?;
    crate::project::decisions::event(root, Some(card_id), &opinion.summary())?;
    Ok(opinion)
}

fn chosen(checks: &ProjectChecks, analyst: Option<&str>) -> Result<(String, CheckerConfig)> {
    let selected = checks.selected()?;
    match analyst {
        None => selected
            .into_iter()
            .next()
            .ok_or_else(|| Error::Config("no checker is configured".to_string())),
        Some(name) => checks
            .checkers
            .get(name)
            .map(|config| (name.to_string(), config.clone()))
            .ok_or_else(|| Error::Config(format!("there is no [checkers.{name}]"))),
    }
}

/// The hypotheses the card's claims and verdicts name, as the project defines them.
fn tested_hypotheses(root: &Path, card_id: &str, found: &[Claim]) -> Result<Vec<Hypothesis>> {
    let mut ids: Vec<String> = found
        .iter()
        .filter_map(|claim| claim.tests.clone())
        .collect();
    ids.extend(claims::read_verdicts(root, card_id)?.into_keys());
    Ok(hypotheses::registry(root)
        .into_iter()
        .filter(|hypothesis| ids.contains(&hypothesis.id))
        .collect())
}

fn judge(card_id: &str, tested: &[Hypothesis]) -> String {
    if tested.is_empty() {
        return format!(
            "Then judge the hypothesis the card states (.rlab/cards/{card_id}.md) against its \
falsification criterion, with the id `card`."
        );
    }
    let lines: Vec<String> = tested
        .iter()
        .map(|hypothesis| {
            let mut line = format!("- {}: {}", hypothesis.id, hypothesis.statement);
            if let Some(supported) = &hypothesis.supported_if {
                line.push_str(&format!(" Supported if: {supported}."));
            }
            if let Some(falsified) = &hypothesis.falsified_if {
                line.push_str(&format!(" Falsified if: {falsified}."));
            }
            line
        })
        .collect();
    format!(
        "Then judge each hypothesis below against its own criteria, which were fixed before \
any run, by its id:\n{}",
        lines.join("\n")
    )
}

fn prompt(card_id: &str, found: &[Claim], tested: &[Hypothesis]) -> String {
    let quantities: Vec<String> = found
        .iter()
        .map(|claim| {
            format!(
                "- `{}`: metric `{}`, aggregated as {:?}",
                claim.id, claim.metric, claim.agg
            )
        })
        .collect();
    format!(
        "You are a second, independent analyst for card `{card_id}` in an Assay research \
project. Another agent ran its experiments and analysed them. Do not read its analysis: \
skip research/experiments/{card_id}/result.md, .rlab/checks/, .rlab/traces/ and the \
card's notes on results. Read the card (.rlab/cards/{card_id}.md) for what was planned, \
the other files in research/experiments/{card_id}/ (plan, config, run script), and every run \
under research/experiments/{card_id}/runs/ (run.json, exit_code, log.txt, metrics.jsonl).\n\n\
For each quantity below, decide yourself which runs belong in it (and which do not, for \
example failed or smoke runs), compute it from the raw metrics.jsonl, and say in `how` \
which runs you used, how you aggregated and why. Give null if it cannot be computed.\n\n\
{}\n\n\
{}\n\n\
Each verdict is supported, refuted or inconclusive, with why. End with a short \
conclusion. Answer with the JSON the schema asks for.",
        quantities.join("\n"),
        judge(card_id, tested)
    )
}

/// Each claim against the second analyst's value: they agree within the claim's
/// tolerance (or a millionth of its size when it has none).
fn compare(found: &[Claim], answered: &[AnsweredClaim]) -> Vec<ClaimComparison> {
    found
        .iter()
        .map(|claim| {
            let answer = answered.iter().find(|answer| answer.id == claim.id);
            let second = answer.and_then(|answer| answer.value);
            let allowed = claim.tol.max(1e-6 * claim.value.abs().max(1.0));
            ClaimComparison {
                id: claim.id.clone(),
                metric: claim.metric.clone(),
                first: claim.value,
                second,
                tol: claim.tol,
                agrees: second.is_some_and(|value| (value - claim.value).abs() <= allowed),
                first_run: claim.run.clone(),
                second_runs: answer.map(|answer| answer.runs.clone()).unwrap_or_default(),
                how: answer.map(|answer| answer.how.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

fn save(root: &Path, opinion: &SecondOpinion) -> Result<()> {
    let path = second_dir(root, &opinion.card).join(format!("{:03}.json", opinion.number));
    let text =
        serde_json::to_string_pretty(opinion).map_err(|source| Error::Trace { line: 0, source })?;
    crate::util::fs::write_atomic(&path, text)
}

/// The card's most recent second analysis.
pub fn latest(root: &Path, card_id: &str) -> Result<Option<SecondOpinion>> {
    let number = next_number(&second_dir(root, card_id))? - 1;
    if number == 0 {
        return Ok(None);
    }
    let path = second_dir(root, card_id).join(format!("{number:03}.json"));
    let text = std::fs::read_to_string(&path).map_err(Error::io(&path))?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|source| Error::Trace { line: 0, source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs::metrics::Agg;

    fn claim(id: &str, value: f64, tol: f64) -> Claim {
        Claim {
            id: id.to_string(),
            metric: "probe_acc".to_string(),
            agg: Agg::Last,
            value,
            tol,
            run: Some("r2".to_string()),
            tests: None,
        }
    }

    fn answered(id: &str, value: Option<f64>) -> AnsweredClaim {
        AnsweredClaim {
            id: id.to_string(),
            value,
            runs: vec!["r2".to_string(), "r3".to_string()],
            how: "mean of the last epoch over seeds".to_string(),
        }
    }

    #[test]
    fn values_within_the_claims_tolerance_agree() {
        let found = [claim("acc", 0.612, 0.005)];
        let compared = compare(&found, &[answered("acc", Some(0.615))]);
        assert!(compared[0].agrees);
        assert_eq!(compared[0].second_runs, ["r2", "r3"]);
    }

    #[test]
    fn values_outside_the_tolerance_disagree() {
        let found = [claim("acc", 0.612, 0.005)];
        let compared = compare(&found, &[answered("acc", Some(0.58))]);
        assert!(!compared[0].agrees);
    }

    #[test]
    fn a_claim_the_analyst_could_not_compute_disagrees() {
        let found = [claim("acc", 0.612, 0.005), claim("loss", 1.2, 0.0)];
        let compared = compare(&found, &[answered("acc", None)]);
        assert!(!compared[0].agrees);
        assert!(!compared[1].agrees);
        assert_eq!(compared[1].how, "");
    }

    #[test]
    fn a_claim_without_tolerance_needs_the_same_value() {
        let found = [claim("loss", 1.2, 0.0)];
        assert!(compare(&found, &[answered("loss", Some(1.2))])[0].agrees);
        assert!(!compare(&found, &[answered("loss", Some(1.21))])[0].agrees);
    }

    #[test]
    fn the_prompt_names_each_quantity_but_not_its_value_or_run() {
        let text = prompt("r0013-x", &[claim("acc", 0.612, 0.005)], &[]);
        assert!(text.contains("`acc`: metric `probe_acc`"));
        assert!(!text.contains("0.612"));
        assert!(!text.contains("r2"));
    }

    #[test]
    fn the_answer_schema_is_closed_and_requires_every_field() {
        let schema = schema();
        assert_eq!(schema["additionalProperties"], false);
        let item = &schema["properties"]["claims"]["items"];
        assert_eq!(item["required"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn the_prompt_gives_each_tested_hypothesis_with_its_criteria() {
        let tested = hypotheses::from_markdown(
            "| ID | Hypothesis | Supported if | Falsified if |\n|---|---|---|---|\n| C4 | Decorr. off collapses | PR <= 3 | any fails |\n",
            "plan.md",
        );
        let text = prompt("r0013-x", &[claim("acc", 0.612, 0.005)], &tested);
        assert!(text.contains(
            "- C4: Decorr. off collapses Supported if: PR <= 3. Falsified if: any fails."
        ));
        let alone = prompt("r0013-x", &[claim("acc", 0.612, 0.005)], &[]);
        assert!(alone.contains("with the id `card`"));
    }
}
