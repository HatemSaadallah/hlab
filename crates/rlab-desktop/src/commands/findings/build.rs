//! The ledger: the project's hypotheses joined to the experiments that test them.

use std::path::Path;

use rlab_core::checker::config::ProjectChecks;
use rlab_core::workflow::hypotheses::{self, Hypothesis};
use rlab_core::workflow::signoff;

use super::experiment::{CardInfo, Experiment, experiment};
use super::view::{
    CardVerdict, ExperimentView, FindingsSummary, FindingsView, HypothesisView, PlanOutcomeKind,
    Standing, VerdictKind,
};

pub fn findings(root: &Path, cards: &[CardInfo], key: &[u8]) -> FindingsView {
    let plan_required = ProjectChecks::load(root)
        .map(|checks| checks.check.enabled && checks.check.plan_review)
        .unwrap_or(false);
    let signoffs = signoff::load(root).unwrap_or_default();
    let experiments: Vec<Experiment> = cards
        .iter()
        .filter_map(|card| experiment(root, card, &signoffs, key, plan_required))
        .collect();
    let mut registry = hypotheses::registry(root);
    let sources = sources(&registry);
    add_undefined(&mut registry, &experiments);
    let hypotheses: Vec<HypothesisView> = registry
        .into_iter()
        .map(|hypothesis| hypothesis_view(hypothesis, &experiments))
        .collect();
    let experiments: Vec<ExperimentView> =
        experiments.into_iter().map(|found| found.view).collect();
    FindingsView {
        has_project: true,
        summary: summary(&hypotheses, &experiments),
        hypotheses,
        experiments,
        sources,
    }
}

fn sources(registry: &[Hypothesis]) -> Vec<String> {
    let mut sources: Vec<String> = Vec::new();
    for hypothesis in registry {
        if !sources.contains(&hypothesis.source) {
            sources.push(hypothesis.source.clone());
        }
    }
    sources
}

/// Hypotheses that claims or verdicts name but no table defines, so their evidence
/// still shows.
fn add_undefined(registry: &mut Vec<Hypothesis>, experiments: &[Experiment]) {
    for found in experiments {
        for id in &found.view.tests {
            if !registry.iter().any(|hypothesis| &hypothesis.id == id) {
                registry.push(Hypothesis {
                    id: id.clone(),
                    statement: "Named by a claim, but no hypothesis table defines it".to_string(),
                    supported_if: None,
                    falsified_if: None,
                    note: None,
                    source: String::new(),
                });
            }
        }
    }
}

fn hypothesis_view(hypothesis: Hypothesis, experiments: &[Experiment]) -> HypothesisView {
    let testing: Vec<&Experiment> = experiments
        .iter()
        .filter(|found| found.view.tests.contains(&hypothesis.id))
        .collect();
    let verdicts: Vec<CardVerdict> = testing
        .iter()
        .flat_map(|found| {
            found
                .verdicts
                .iter()
                .filter(|(id, _)| id == &hypothesis.id)
                .map(|(_, verdict)| CardVerdict {
                    card_id: found.view.card_id.clone(),
                    verdict: *verdict,
                    why: String::new(),
                })
        })
        .collect();
    let second_verdicts = testing
        .iter()
        .flat_map(|found| {
            found
                .second_verdicts
                .iter()
                .filter(|(id, _, _)| id == &hypothesis.id)
                .map(|(_, verdict, why)| CardVerdict {
                    card_id: found.view.card_id.clone(),
                    verdict: *verdict,
                    why: why.clone(),
                })
        })
        .collect();
    HypothesisView {
        standing: standing(&verdicts, testing.len()),
        cards: testing
            .iter()
            .map(|found| found.view.card_id.clone())
            .collect(),
        id: hypothesis.id,
        statement: hypothesis.statement,
        supported_if: hypothesis.supported_if,
        falsified_if: hypothesis.falsified_if,
        note: hypothesis.note,
        source: hypothesis.source,
        verdicts,
        second_verdicts,
    }
}

/// Where a hypothesis stands from the agents' verdicts on it.
pub fn standing(verdicts: &[CardVerdict], testing: usize) -> Standing {
    let Some(first) = verdicts.first() else {
        return if testing == 0 {
            Standing::NotTested
        } else {
            Standing::InProgress
        };
    };
    if verdicts
        .iter()
        .any(|verdict| verdict.verdict != first.verdict)
    {
        return Standing::Mixed;
    }
    match first.verdict {
        VerdictKind::Supported => Standing::Supported,
        VerdictKind::Refuted => Standing::Refuted,
        VerdictKind::Inconclusive => Standing::Inconclusive,
    }
}

fn summary(hypotheses: &[HypothesisView], experiments: &[ExperimentView]) -> FindingsSummary {
    let count = |standing: Standing| {
        hypotheses
            .iter()
            .filter(|hypothesis| hypothesis.standing == standing)
            .count() as u32
    };
    let claims: Vec<_> = experiments.iter().flat_map(|found| &found.claims).collect();
    let compared: Vec<_> = claims
        .iter()
        .filter_map(|claim| claim.second.as_ref())
        .collect();
    let plans: Vec<_> = experiments
        .iter()
        .filter_map(|found| found.plan.as_ref())
        .collect();
    let supported = count(Standing::Supported);
    let refuted = count(Standing::Refuted);
    FindingsSummary {
        hypotheses: hypotheses.len() as u32,
        supported,
        refuted,
        open: hypotheses.len() as u32 - supported - refuted,
        claims: claims.len() as u32,
        holding: claims.iter().filter(|claim| claim.holds).count() as u32,
        signed: claims.iter().filter(|claim| claim.signed.is_some()).count() as u32,
        compared: compared.len() as u32,
        agreeing: compared.iter().filter(|second| second.agrees).count() as u32,
        plans_passed: plans
            .iter()
            .filter(|plan| plan.outcome == PlanOutcomeKind::Passed)
            .count() as u32,
        plans_failed: plans
            .iter()
            .filter(|plan| plan.outcome == PlanOutcomeKind::Failed)
            .count() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rlab_core::types::Status;

    const KEY: &[u8] = b"test key";

    fn card(id: &str) -> CardInfo {
        CardInfo {
            id: id.to_string(),
            title: format!("Title of {id}"),
            status: Status::Implement,
            analysis: None,
        }
    }

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let research = dir.path().join("research/experiments");
        std::fs::create_dir_all(research.join("e2")).unwrap();
        std::fs::write(
            research.join("plan.md"),
            "| ID | Hypothesis | Supported if | Falsified if |\n|---|---|---|---|\n\
             | **C4** | Decorr. off collapses | PR <= 3 | any fails |\n\
             | **C6** | Shuffling hurts | margin | fails |\n",
        )
        .unwrap();
        std::fs::write(
            research.join("e2/result.md"),
            "---\nclaims:\n  - metric: pr\n    agg: last\n    value: 2.5\n    tol: 0.1\n    tests: C4\nverdicts:\n  C4: supported\n---\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn a_hypothesis_is_joined_to_the_experiment_whose_claims_test_it() {
        let dir = project();
        let view = findings(dir.path(), &[card("e1"), card("e2")], KEY);
        assert_eq!(view.experiments.len(), 1, "e1 has nothing to show");
        let c4 = &view.hypotheses[0];
        assert_eq!(c4.id, "C4");
        assert_eq!(c4.cards, ["e2"]);
        assert_eq!(c4.standing, Standing::Supported);
        assert_eq!(view.hypotheses[1].standing, Standing::NotTested);
        assert_eq!(view.sources, ["research/experiments/plan.md"]);
    }

    #[test]
    fn a_claim_without_an_id_is_named_by_its_place() {
        let dir = project();
        let view = findings(dir.path(), &[card("e2")], KEY);
        let claim = &view.experiments[0].claims[0];
        assert_eq!(claim.id, "c1");
        assert_eq!(claim.macro_text, "\\assayclaim{e2}{c1}");
        assert_eq!(view.summary.claims, 1);
        assert_eq!(view.summary.signed, 0);
    }

    #[test]
    fn disagreeing_verdicts_make_a_hypothesis_mixed() {
        let verdict = |verdict| CardVerdict {
            card_id: "e".to_string(),
            verdict,
            why: String::new(),
        };
        let mixed = [
            verdict(VerdictKind::Supported),
            verdict(VerdictKind::Refuted),
        ];
        assert_eq!(standing(&mixed, 2), Standing::Mixed);
        assert_eq!(standing(&[], 1), Standing::InProgress);
        assert_eq!(standing(&[], 0), Standing::NotTested);
    }
}
