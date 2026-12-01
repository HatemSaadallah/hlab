//! Machine-checkable claims. A result file lists its claims in YAML frontmatter:
//!
//! ```yaml
//! ---
//! claims:
//!   - id: c1
//!     metric: val/loss
//!     agg: min          # last | min | max | mean
//!     value: 0.42
//!     tol: 0.01
//!     run: r3           # optional; default: the newest successful full run
//! excluded:             # optional; why a same-config run is not cited in `claims:`
//!   r2: "diagnostic run before fixing the data loader"
//! ---
//! ```
//!
//! Assay recomputes every claim from the run's `metrics.jsonl`. A paper note may link its
//! numbers to ours with `ours: <card>#<claim>`; the link must resolve.

use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};

use crate::runs::metrics::{self, Agg};
use crate::runs::record;
use crate::types::Kind;
use crate::types::RunKind;

#[derive(Debug, Clone, Deserialize)]
pub struct Claim {
    /// Named by the agent; a claim without one is called c1, c2… by its place in the list.
    #[serde(default)]
    pub id: String,
    pub metric: String,
    pub agg: Agg,
    pub value: f64,
    #[serde(default)]
    pub tol: f64,
    #[serde(default)]
    pub run: Option<String>,
    /// The hypothesis this claim is evidence for, by its id in the project's
    /// hypothesis table (see [`super::hypotheses`]).
    #[serde(default)]
    pub tests: Option<String>,
}

/// What a card's analysis concludes about a hypothesis it tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Supported,
    Refuted,
    Inconclusive,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PaperClaim {
    pub id: String,
    #[serde(default)]
    pub ours: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Frontmatter {
    #[serde(default)]
    claims: Vec<Claim>,
    /// Runs with the same config intentionally omitted from `claims:`, mapped to why.
    #[serde(default)]
    excluded: std::collections::BTreeMap<String, String>,
    /// The agent's verdict on each hypothesis the card tests, by hypothesis id.
    #[serde(default)]
    verdicts: std::collections::BTreeMap<String, Verdict>,
}

#[derive(Debug, Default, Deserialize)]
struct PaperFrontmatter {
    #[serde(default)]
    claims: Vec<PaperClaim>,
}

/// Kinds whose result must make at least one checkable claim.
const MUST_CLAIM: [Kind; 4] = [
    Kind::Experiment,
    Kind::Finetune,
    Kind::Eval,
    Kind::Reproduce,
];

fn frontmatter(text: &str) -> &str {
    text.strip_prefix("---\n")
        .and_then(|rest| rest.find("\n---").map(|end| &rest[..=end]))
        .unwrap_or("")
}

pub fn result_path(root: &Path, card_id: &str) -> std::path::PathBuf {
    root.join("research/experiments")
        .join(card_id)
        .join("result.md")
}

pub fn read_claims(root: &Path, card_id: &str) -> Result<Option<Vec<Claim>>> {
    Ok(read_result(root, card_id)?.map(|front| front.claims))
}

/// The agent's verdicts in the card's result.md, by hypothesis id.
pub fn read_verdicts(
    root: &Path,
    card_id: &str,
) -> Result<std::collections::BTreeMap<String, Verdict>> {
    Ok(read_result(root, card_id)?
        .map(|front| front.verdicts)
        .unwrap_or_default())
}

fn read_result(root: &Path, card_id: &str) -> Result<Option<Frontmatter>> {
    let path = result_path(root, card_id);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(None);
    };
    let yaml = frontmatter(&text);
    if yaml.trim().is_empty() {
        return Ok(Some(Frontmatter::default()));
    }
    let mut parsed: Frontmatter =
        serde_saphyr::from_str(yaml).map_err(|err| Error::from(err).in_file(&path))?;
    for (index, claim) in parsed.claims.iter_mut().enumerate() {
        if claim.id.trim().is_empty() {
            claim.id = format!("c{}", index + 1);
        }
    }
    Ok(Some(parsed))
}

/// Recompute one claim. `Ok(None)` means it holds; `Ok(Some(reason))` means it does not.
pub fn verify(root: &Path, card_id: &str, claim: &Claim) -> Result<Option<String>> {
    let front = read_result(root, card_id)?.unwrap_or_default();
    verify_in(root, card_id, claim, &front)
}

fn verify_in(
    root: &Path,
    card_id: &str,
    claim: &Claim,
    front: &Frontmatter,
) -> Result<Option<String>> {
    // Runs from before the substep was redone or made out of date never back a claim.
    let counts_from = crate::project::plan::load_manifest(root)?
        .map_or(1, |manifest| manifest.results_count_from(card_id));
    let run = match &claim.run {
        Some(run) => record::list(root, card_id)?
            .into_iter()
            .find(|record| &record.run == run),
        None => record::latest_success(root, card_id, RunKind::Full, counts_from)?,
    };
    let Some(run) = run else {
        return Ok(Some(format!(
            "claim {}: no matching successful run",
            claim.id
        )));
    };
    if run.workflow_revision < counts_from {
        return Ok(Some(format!(
            "claim {} cites run {}, started under workflow revision {}; this substep changed in revision {counts_from}, so only runs since then count",
            claim.id, run.run, run.workflow_revision
        )));
    }
    if let Some(reason) = picked_among_repeats(root, card_id, claim, &run, counts_from, front)? {
        return Ok(Some(reason));
    }
    let path = run.dir(root).join("metrics.jsonl");
    if !path.exists() {
        return Ok(Some(format!(
            "claim {}: run {} has no metrics.jsonl",
            claim.id, run.run
        )));
    }
    match crate::runs::fingerprint::verify(root, &run)? {
        crate::runs::fingerprint::Verdict::Intact => {}
        crate::runs::fingerprint::Verdict::Missing => {
            return Ok(Some(format!(
                "claim {}: Assay has not recorded run {}'s fingerprint yet (it fingerprints a run when it sees it finish); run `rlab runs {card_id}` and check again",
                claim.id, run.run
            )));
        }
        crate::runs::fingerprint::Verdict::Changed(files) => {
            return Ok(Some(format!(
                "claim {}: run {}'s {} changed after the run ended, so it cannot back a claim; only the researcher can accept the new files (Runs tab)",
                claim.id,
                run.run,
                files.join(", ")
            )));
        }
    }
    let rows = metrics::read(&path)?;
    let values = metrics::series(&rows, &claim.metric);
    let Some(actual) = metrics::aggregate(&values, claim.agg) else {
        return Ok(Some(format!(
            "claim {}: run {} never logged `{}`",
            claim.id, run.run, claim.metric
        )));
    };
    let tolerance = claim.tol.max(1e-9);
    if (actual - claim.value).abs() > tolerance {
        return Ok(Some(format!(
            "claim {} says {} {:?} = {} but run {} gives {actual:.6}",
            claim.id, claim.metric, claim.agg, claim.value, run.run
        )));
    }
    Ok(None)
}

/// A claim that cites one hand-picked run while other successful runs used the same
/// config is cherry-picking unless those runs are also cited in `result.md` or listed
/// with a non-empty reason under `excluded:`.
fn picked_among_repeats(
    root: &Path,
    card_id: &str,
    claim: &Claim,
    run: &record::RunRecord,
    counts_from: u32,
    front: &Frontmatter,
) -> Result<Option<String>> {
    if claim.run.is_none() || run.config_hash.is_none() {
        return Ok(None);
    }
    let mut accounted: std::collections::BTreeSet<String> = front
        .claims
        .iter()
        .filter_map(|other| other.run.clone())
        .collect();
    if front.claims.iter().any(|other| other.run.is_none())
        && let Some(latest) = record::latest_success(root, card_id, RunKind::Full, counts_from)?
    {
        accounted.insert(latest.run);
    }
    for (run_id, reason) in &front.excluded {
        if !reason.trim().is_empty() {
            accounted.insert(run_id.clone());
        }
    }
    let repeats: Vec<String> = record::list(root, card_id)?
        .into_iter()
        .filter(|other| other.run != run.run && other.kind == RunKind::Full)
        .filter(|other| other.workflow_revision >= counts_from)
        .filter(|other| other.config_hash == run.config_hash)
        .filter(|other| !accounted.contains(&other.run))
        .filter(|other| other.local_state(root) == crate::types::RunState::Finished(0))
        .map(|other| other.run)
        .collect();
    if repeats.is_empty() {
        return Ok(None);
    }
    let example = &repeats[0];
    Ok(Some(format!(
        "claim {} cites only {} but {} ran the same config; report all of them in `claims:` (or `rlab metrics ci`) or say why under frontmatter `excluded:` (e.g. `excluded: {{ {example}: \"reason\" }}`)",
        claim.id,
        run.run,
        repeats.join(", ")
    )))
}

/// Every reason the card's claims fail, empty if they all hold.
pub fn check_card(root: &Path, card_id: &str, kind: Kind) -> Result<Vec<String>> {
    let mut reasons = Vec::new();
    match read_result(root, card_id)? {
        None => {}
        Some(front) if front.claims.is_empty() && MUST_CLAIM.contains(&kind) => {
            reasons.push("result.md has no `claims:` in its frontmatter".to_string());
        }
        Some(front) => {
            for claim in &front.claims {
                reasons.extend(verify_in(root, card_id, claim, &front)?);
            }
        }
    }
    reasons.extend(check_paper_links(root, card_id)?);
    Ok(reasons)
}

/// Every reason the claims the card states fail, without requiring any: a substep that
/// reports no numbers has nothing to recompute. A result.md Assay cannot read is a reason.
pub fn check_stated(root: &Path, card_id: &str) -> Result<Vec<String>> {
    let front = match read_result(root, card_id) {
        Ok(front) => front.unwrap_or_default(),
        Err(error) => return Ok(vec![format!("result.md cannot be read: {error}")]),
    };
    let mut reasons = Vec::new();
    for claim in &front.claims {
        reasons.extend(verify_in(root, card_id, claim, &front)?);
    }
    Ok(reasons)
}

/// Every `ours: <card>#<claim>` in the card's paper note must name an existing claim.
fn check_paper_links(root: &Path, card_id: &str) -> Result<Vec<String>> {
    let path = root.join("research/papers").join(format!("{card_id}.md"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    let yaml = frontmatter(&text);
    if yaml.trim().is_empty() {
        return Ok(Vec::new());
    }
    let paper: PaperFrontmatter =
        serde_saphyr::from_str(yaml).map_err(|err| Error::from(err).in_file(&path))?;
    let mut reasons = Vec::new();
    for claim in paper.claims {
        let Some(link) = claim.ours else {
            continue;
        };
        let Some((card, ours)) = link.split_once('#') else {
            reasons.push(format!(
                "paper claim {}: `ours` must be <card>#<claim>, got {link}",
                claim.id
            ));
            continue;
        };
        let exists =
            read_claims(root, card)?.is_some_and(|claims| claims.iter().any(|c| c.id == ours));
        if !exists {
            reasons.push(format!(
                "paper claim {} links to {link}, which does not exist",
                claim.id
            ));
        }
    }
    Ok(reasons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs::record::RunRecord;

    fn write(root: &Path, relative: &str, text: &str) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn finished_run(root: &Path, metrics: &str) {
        let run = RunRecord {
            run: "r1".into(),
            card: "e1".into(),
            kind: RunKind::Full,
            target: "local".into(),
            started_ms: 1,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: Some("h".into()),
            workflow_revision: 1,
        };
        run.save(root).unwrap();
        write(
            root,
            "research/experiments/e1/runs/r1/metrics.jsonl",
            metrics,
        );
        write(root, "research/experiments/e1/runs/r1/exit_code", "0\n");
        crate::runs::fingerprint::seal(root, &run).unwrap();
    }

    fn result(root: &Path, value: f64) {
        let text = format!(
            "---\nclaims:\n  - id: c1\n    metric: loss\n    agg: min\n    value: {value}\n    tol: 0.001\n---\nLoss fell.\n"
        );
        write(root, "research/experiments/e1/result.md", &text);
    }

    #[test]
    fn claim_matching_the_metrics_holds() {
        let dir = tempfile::tempdir().unwrap();
        finished_run(
            dir.path(),
            "{\"step\":1,\"loss\":0.9}\n{\"step\":2,\"loss\":0.4}\n",
        );
        result(dir.path(), 0.4);
        assert!(
            check_card(dir.path(), "e1", Kind::Experiment)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_run_from_before_the_substep_was_redone_backs_no_claim() {
        use crate::project::plan::proposal::tests::{proposal, substep};
        use crate::project::plan::{ChangeRecord, WorkflowManifest};
        let dir = tempfile::tempdir().unwrap();
        finished_run(
            dir.path(),
            "{\"step\":1,\"loss\":0.9}\n{\"step\":2,\"loss\":0.4}\n",
        );
        result(dir.path(), 0.4);
        let manifest = WorkflowManifest {
            id: "workflow-x".into(),
            prompt: String::new(),
            proposal: proposal(vec![substep("train", &[])]),
            tasks: [("train".to_string(), "e1".to_string())].into(),
            revision: 2,
            retired: Vec::new(),
            changes: [(
                "train".to_string(),
                ChangeRecord {
                    revision: 2,
                    change: crate::types::ChangeKind::Redo,
                    note: "use notebooks".into(),
                },
            )]
            .into(),
        };
        crate::util::fs::write_json(
            &crate::project::layout::workflow_path(dir.path()),
            &manifest,
        )
        .unwrap();
        let reasons = check_card(dir.path(), "e1", Kind::Experiment).unwrap();
        assert_eq!(reasons, ["claim c1: no matching successful run"]);
        let cited = "---\nclaims:\n  - id: c1\n    metric: loss\n    agg: min\n    value: 0.4\n    run: r1\n---\n";
        write(dir.path(), "research/experiments/e1/result.md", cited);
        let reasons = check_card(dir.path(), "e1", Kind::Experiment).unwrap();
        assert!(
            reasons[0].contains("started under workflow revision 1"),
            "{reasons:?}"
        );
    }

    #[test]
    fn inflated_claim_is_caught() {
        let dir = tempfile::tempdir().unwrap();
        finished_run(
            dir.path(),
            "{\"step\":1,\"loss\":0.9}\n{\"step\":2,\"loss\":0.4}\n",
        );
        result(dir.path(), 0.3);
        let reasons = check_card(dir.path(), "e1", Kind::Experiment).unwrap();
        assert!(reasons[0].contains("run r1 gives 0.400000"));
    }

    #[test]
    fn experiment_result_without_claims_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "research/experiments/e1/result.md",
            "It worked.\n",
        );
        assert_eq!(
            check_card(dir.path(), "e1", Kind::Experiment)
                .unwrap()
                .len(),
            1
        );
    }

    fn add_same_config_run(root: &Path, id: &str, metrics: &str) {
        let first = root.join("research/experiments/e1/runs/r1/run.json");
        let mut next: RunRecord =
            serde_json::from_str(&std::fs::read_to_string(first).unwrap()).unwrap();
        next.run = id.into();
        next.save(root).unwrap();
        write(
            root,
            &format!("research/experiments/e1/runs/{id}/exit_code"),
            "0\n",
        );
        write(
            root,
            &format!("research/experiments/e1/runs/{id}/metrics.jsonl"),
            metrics,
        );
        crate::runs::fingerprint::seal(root, &next).unwrap();
    }

    #[test]
    fn citing_one_of_several_identical_runs_is_cherry_picking() {
        let dir = tempfile::tempdir().unwrap();
        finished_run(dir.path(), "{\"step\":1,\"loss\":0.4}\n");
        add_same_config_run(dir.path(), "r2", "{\"step\":1,\"loss\":0.9}\n");
        let text = "---\nclaims:\n  - id: c1\n    metric: loss\n    agg: min\n    value: 0.4\n    tol: 0.001\n    run: r1\n---\n";
        write(dir.path(), "research/experiments/e1/result.md", text);
        let reasons = check_card(dir.path(), "e1", Kind::Experiment).unwrap();
        assert!(reasons[0].contains("r2 ran the same config"), "{reasons:?}");
    }

    #[test]
    fn reporting_all_same_config_runs_is_not_cherry_picking() {
        let dir = tempfile::tempdir().unwrap();
        finished_run(dir.path(), "{\"step\":1,\"loss\":0.4}\n");
        add_same_config_run(dir.path(), "r2", "{\"step\":1,\"pixels_acc\":0.2}\n");
        add_same_config_run(dir.path(), "r3", "{\"step\":1,\"loss\":0.1}\n");
        let text = "\
---
claims:
  - id: c1
    metric: loss
    agg: min
    value: 0.4
    tol: 0.001
    run: r1
  - id: c2
    metric: pixels_acc
    agg: last
    value: 0.2
    tol: 0.001
    run: r2
  - id: c3
    metric: loss
    agg: min
    value: 0.1
    tol: 0.001
    run: r3
---
";
        write(dir.path(), "research/experiments/e1/result.md", text);
        assert!(
            check_card(dir.path(), "e1", Kind::Experiment)
                .unwrap()
                .is_empty()
        );
        let claims = read_claims(dir.path(), "e1").unwrap().unwrap();
        for claim in &claims {
            assert_eq!(verify(dir.path(), "e1", claim).unwrap(), None);
        }
    }

    #[test]
    fn excluding_a_same_config_run_with_a_reason_is_allowed() {
        let dir = tempfile::tempdir().unwrap();
        finished_run(dir.path(), "{\"step\":1,\"loss\":0.4}\n");
        add_same_config_run(dir.path(), "r2", "{\"step\":1,\"loss\":0.9}\n");
        let text = "\
---
claims:
  - id: c1
    metric: loss
    agg: min
    value: 0.4
    tol: 0.001
    run: r1
excluded:
  r2: diagnostic run before fixing data loader
---
";
        write(dir.path(), "research/experiments/e1/result.md", text);
        assert!(
            check_card(dir.path(), "e1", Kind::Experiment)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn excluding_a_same_config_run_with_a_blank_reason_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        finished_run(dir.path(), "{\"step\":1,\"loss\":0.4}\n");
        add_same_config_run(dir.path(), "r2", "{\"step\":1,\"loss\":0.9}\n");
        let text = "\
---
claims:
  - id: c1
    metric: loss
    agg: min
    value: 0.4
    tol: 0.001
    run: r1
excluded:
  r2: \"   \"
---
";
        write(dir.path(), "research/experiments/e1/result.md", text);
        let reasons = check_card(dir.path(), "e1", Kind::Experiment).unwrap();
        assert!(
            reasons
                .first()
                .is_some_and(|r| r.contains("r2 ran the same config")),
            "{reasons:?}"
        );
    }

    #[test]
    fn metrics_changed_after_the_run_ended_back_no_claim() {
        let dir = tempfile::tempdir().unwrap();
        finished_run(dir.path(), "{\"step\":1,\"loss\":0.4}\n");
        result(dir.path(), 0.1);
        write(
            dir.path(),
            "research/experiments/e1/runs/r1/metrics.jsonl",
            "{\"step\":1,\"loss\":0.1}\n",
        );
        let reasons = check_card(dir.path(), "e1", Kind::Experiment).unwrap();
        assert!(
            reasons[0].contains("metrics.jsonl changed after the run ended"),
            "{reasons:?}"
        );
    }

    #[test]
    fn paper_link_to_a_missing_claim_is_caught() {
        let dir = tempfile::tempdir().unwrap();
        finished_run(dir.path(), "{\"step\":1,\"loss\":0.4}\n");
        result(dir.path(), 0.4);
        write(
            dir.path(),
            "research/papers/p2.md",
            "---\nclaims:\n  - id: p1\n    ours: e1#c9\n---\n",
        );
        let reasons = check_card(dir.path(), "p2", Kind::Lit).unwrap();
        assert!(reasons[0].contains("e1#c9"));
    }
}
