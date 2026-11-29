//! Review an experiment's plan before compute is spent on it.
//!
//! Published evaluations of research agents find most failures are visible in the plan
//! (a run that cannot answer its hypothesis, hardware that does not fit the workload, a
//! budget the smoke run already shows is too small), and that reviewing finished work
//! catches them only after the GPU hours are gone. When `[check] plan_review = true`, a
//! full run needs a plan review of its current `config.yaml` and `run.sh` that did not
//! fail. Reviews are kept in `research/checks/<card>/plan/NNN.{json,md}`.
//!
//! A checker that cannot run (a usage limit, a timeout) makes the review *unavailable*,
//! which lets the run start and says so in the decision log: a limit is never a failure.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::config::ProjectChecks;
use super::verdict::{CheckerResult, Finding};
use super::{backends, checks_dir, next_number, rubric_text, runs_listing, skill_flags};
use crate::error::{Error, Result};
use crate::project::Project;
use crate::runs::{budget, record, runner};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanOutcome {
    Passed,
    Failed,
    /// No checker could answer, so the run may start without a review.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanReview {
    pub number: u32,
    pub card: String,
    /// The `config.yaml` and `run.sh` the review read; another config needs another review.
    pub config_hash: Option<String>,
    pub outcome: PlanOutcome,
    pub results: Vec<CheckerResult>,
    /// Checkers that could not run, and why.
    pub errors: Vec<String>,
    pub reviewed_ms: u64,
}

impl PlanReview {
    pub fn summary(&self) -> String {
        let word = match self.outcome {
            PlanOutcome::Passed => "passed",
            PlanOutcome::Failed => "failed",
            PlanOutcome::Unavailable => "could not run",
        };
        format!("Plan review {:03} {word}", self.number)
    }

    /// The findings that made it fail, worst first.
    pub fn blocking(&self) -> Vec<&Finding> {
        let mut findings: Vec<&Finding> = self
            .results
            .iter()
            .filter(|result| !result.passed)
            .flat_map(|result| &result.verdict.findings)
            .filter(|finding| finding.severity != crate::types::Severity::Minor)
            .collect();
        findings.sort_by_key(|finding| finding.severity != crate::types::Severity::Blocker);
        findings
    }

    pub fn markdown(&self) -> String {
        let mut lines = vec![format!("# {} for `{}`\n", self.summary(), self.card)];
        for result in &self.results {
            let word = if result.passed { "pass" } else { "fail" };
            lines.push(format!(
                "## {} ({word})\n\n{}\n",
                result.checker, result.verdict.summary
            ));
            for finding in &result.verdict.findings {
                lines.push(format!(
                    "- **{:?}** `{}`: {}",
                    finding.severity, finding.file, finding.message
                ));
            }
        }
        for error in &self.errors {
            lines.push(format!("- Could not run: {error}"));
        }
        lines.join("\n") + "\n"
    }
}

pub fn plan_dir(root: &Path, card_id: &str) -> PathBuf {
    checks_dir(root, card_id).join("plan")
}

/// Review the card's plan with every configured checker and keep the result.
pub fn review(root: &Path, card_id: &str, homes: &crate::skills::SkillHomes) -> Result<PlanReview> {
    let project = Project::load(root)?;
    let card = project
        .card(card_id)
        .ok_or_else(|| Error::UnknownCard(card_id.to_string()))?;
    let checks = ProjectChecks::load(root)?;
    let dir = plan_dir(root, card_id);
    let number = next_number(&dir)?;
    let prompt = plan_prompt(root, card_id, &card.meta.title, &checks);
    let work_dir = crate::project::layout::check_work_dir(root)
        .join(card_id)
        .join(format!("plan-{number:03}"));
    let files = backends::CheckFiles::write(&work_dir, &prompt)?;
    let skills = skill_flags::checker_skills(root, &checks, homes)?;
    let mut results = Vec::new();
    let mut errors = Vec::new();
    for (name, config) in checks.selected()? {
        match backends::run(&name, &config, root, card_id, &files, &skills) {
            Ok(verdict) => results.push(CheckerResult {
                checker: name,
                passed: verdict.passed(),
                verdict,
            }),
            Err(error @ Error::Checker { .. }) => errors.push(error.to_string()),
            Err(other) => return Err(other),
        }
    }
    let review = PlanReview {
        number,
        card: card_id.to_string(),
        config_hash: runner::config_hash(root, card_id),
        outcome: outcome(&results, &checks),
        results,
        errors,
        reviewed_ms: record::now_ms(),
    };
    save(root, &review)?;
    crate::project::decisions::event(root, Some(card_id), &review.summary())?;
    Ok(review)
}

fn outcome(results: &[CheckerResult], checks: &ProjectChecks) -> PlanOutcome {
    if results.is_empty() {
        return PlanOutcome::Unavailable;
    }
    let passed = results.iter().filter(|result| result.passed).count();
    if checks.check.policy.passes(passed, results.len()) {
        PlanOutcome::Passed
    } else {
        PlanOutcome::Failed
    }
}

fn save(root: &Path, review: &PlanReview) -> Result<()> {
    let dir = plan_dir(root, &review.card);
    let text =
        serde_json::to_string_pretty(review).map_err(|source| Error::Trace { line: 0, source })?;
    crate::util::fs::write_atomic(&dir.join(format!("{:03}.json", review.number)), text)?;
    crate::util::fs::write_atomic(
        &dir.join(format!("{:03}.md", review.number)),
        review.markdown(),
    )
}

/// The card's most recent plan review.
pub fn latest(root: &Path, card_id: &str) -> Result<Option<PlanReview>> {
    let number = next_number(&plan_dir(root, card_id))? - 1;
    if number == 0 {
        return Ok(None);
    }
    let path = plan_dir(root, card_id).join(format!("{number:03}.json"));
    let text = std::fs::read_to_string(&path).map_err(Error::io(&path))?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|source| Error::Trace { line: 0, source })
}

/// Refuse a full run whose current plan was not reviewed, or failed its review.
pub fn gate(root: &Path, card_id: &str) -> Result<()> {
    let checks = ProjectChecks::load(root)?;
    if !checks.check.enabled || !checks.check.plan_review {
        return Ok(());
    }
    let current = runner::config_hash(root, card_id);
    let review = latest(root, card_id)?.filter(|review| review.config_hash == current);
    refusal(card_id, review.as_ref()).map_or(Ok(()), |reason| Err(Error::Config(reason)))
}

/// Why a full run may not start yet, if it may not.
fn refusal(card_id: &str, review: Option<&PlanReview>) -> Option<String> {
    let Some(review) = review else {
        return Some(format!(
            "A full run needs a review of its plan first, so problems are caught before compute \
is spent. Run `rlab review-plan {card_id}` (it takes a few minutes; allow up to 15), fix \
what it finds, then start the run again. Smoke runs do not need it."
        ));
    };
    if review.outcome != PlanOutcome::Failed {
        return None;
    }
    let findings: Vec<String> = review
        .blocking()
        .iter()
        .map(|finding| {
            format!(
                "- {:?} {}: {}",
                finding.severity, finding.file, finding.message
            )
        })
        .collect();
    Some(format!(
        "{} (research/checks/{card_id}/plan/{:03}.md):\n{}\nChange the plan (config.yaml, \
run.sh or the code) and run `rlab review-plan {card_id}` again. If you disagree with a \
finding, ask the researcher with ask_user.",
        review.summary(),
        review.number,
        findings.join("\n")
    ))
}

fn plan_prompt(root: &Path, card_id: &str, title: &str, checks: &ProjectChecks) -> String {
    let runs = runs_listing(root, card_id);
    let rubrics = rubric_text(root, checks);
    let budget = budget::usage(root, card_id).map_or_else(
        |_| "unknown".to_string(),
        |usage| match usage.budget_hours {
            Some(hours) => format!("{:.2} of {hours:.2} GPU-hours used", usage.used_hours),
            None => format!("{:.2} GPU-hours used, no budget set", usage.used_hours),
        },
    );
    format!(
        "You are the independent checker for card `{card_id}` (\"{title}\") in an Assay research \
project. Its full run has not started. Review the PLAN read-only, now, while problems are \
cheap: a full run that cannot answer its question wastes hours of compute.\n\n\
Read: research/cards/{card_id}.md, research/experiments/{card_id}/hypothesis.md, config.yaml, \
run.sh and the code run.sh calls, research/program.md and research/decision-log.md if present \
(decisions the researcher made), ~/.config/rlab/targets.toml for the compute targets, and the \
smoke runs below (their log.txt and metrics.jsonl under research/experiments/{card_id}/runs/).\n\n\
Budget: {budget}.\n{runs}\n\n\
Check at least:\n\
- The run can answer the hypothesis and its falsification criterion; the primary metric, \
the baseline and the comparison are fixed before the run, not chosen after.\n\
- Seeds: enough to report a spread (at least 3 for a claim), each recorded.\n\
- Data: splits are fixed; test data is never used for training, tuning, early stopping or \
model selection.\n\
- Compute: from the smoke runs' timing, the full run fits its budget and the target's time \
limit; the hardware fits the workload (a model bound by data loading gains nothing from a \
larger GPU); jobs per user and storage quotas are respected.\n\
- Outputs: every metric the claims will need is logged per seed; large checkpoints are not \
written where they fill a quota.\n\
- The plan matches what the researcher decided in the decision log and the card.\n\
{rubrics}\n\
Answer with the verdict JSON. Use blocker or major for anything that would waste the run or \
make its result unusable, minor for suggestions. Say pass only if there are no blocker or \
major findings."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checker::verdict::Verdict;
    use crate::types::Severity;

    fn result(passed: bool, severity: Severity) -> CheckerResult {
        CheckerResult {
            checker: "codex".to_string(),
            passed,
            verdict: Verdict {
                verdict: if passed { "pass" } else { "fail" }.to_string(),
                summary: "plan".to_string(),
                findings: vec![Finding {
                    severity,
                    file: "config.yaml".to_string(),
                    line: None,
                    message: "A100 is slower than the cluster slice for this loader".to_string(),
                    suggested_fix: String::new(),
                }],
            },
        }
    }

    fn review(outcome: PlanOutcome, results: Vec<CheckerResult>) -> PlanReview {
        PlanReview {
            number: 2,
            card: "r0013-ablate".to_string(),
            config_hash: Some("abc".to_string()),
            outcome,
            results,
            errors: Vec::new(),
            reviewed_ms: 0,
        }
    }

    #[test]
    fn a_full_run_without_a_review_is_refused_with_the_command_to_run() {
        let reason = refusal("r0013-ablate", None).unwrap();
        assert!(reason.contains("rlab review-plan r0013-ablate"));
    }

    #[test]
    fn a_failed_review_is_refused_with_its_blocking_findings() {
        let failed = review(PlanOutcome::Failed, vec![result(false, Severity::Major)]);
        let reason = refusal("r0013-ablate", Some(&failed)).unwrap();
        assert!(reason.contains("A100 is slower"));
        assert!(reason.contains("plan/002.md"));
    }

    #[test]
    fn a_passed_or_unavailable_review_lets_the_run_start() {
        let passed = review(PlanOutcome::Passed, vec![result(true, Severity::Minor)]);
        assert_eq!(refusal("r0013-ablate", Some(&passed)), None);
        let unavailable = review(PlanOutcome::Unavailable, Vec::new());
        assert_eq!(refusal("r0013-ablate", Some(&unavailable)), None);
    }

    #[test]
    fn no_checker_answering_makes_the_review_unavailable_not_failed() {
        let checks = ProjectChecks::default();
        assert_eq!(outcome(&[], &checks), PlanOutcome::Unavailable);
        let failing = [result(false, Severity::Blocker)];
        assert_eq!(outcome(&failing, &checks), PlanOutcome::Failed);
    }

    #[test]
    fn the_gate_refuses_only_when_plan_review_is_on() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(gate(root, "r0001-x").is_ok());
        let config = crate::project::layout::config_path(root);
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, "[check]\nplan_review = true\n").unwrap();
        let refused = gate(root, "r0001-x").unwrap_err().to_string();
        assert!(refused.contains("rlab review-plan r0001-x"));
    }

    #[test]
    fn a_review_of_another_config_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let config = crate::project::layout::config_path(root);
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, "[check]\nplan_review = true\n").unwrap();
        let experiment = root.join("research/experiments/r0001-x");
        std::fs::create_dir_all(&experiment).unwrap();
        std::fs::write(experiment.join("config.yaml"), "lr: 0.1\n").unwrap();
        let mut passed = review(PlanOutcome::Passed, Vec::new());
        passed.card = "r0001-x".to_string();
        passed.number = 1;
        passed.config_hash = runner::config_hash(root, "r0001-x");
        save(root, &passed).unwrap();
        assert!(gate(root, "r0001-x").is_ok());
        std::fs::write(experiment.join("config.yaml"), "lr: 0.2\n").unwrap();
        assert!(gate(root, "r0001-x").is_err());
    }
}
