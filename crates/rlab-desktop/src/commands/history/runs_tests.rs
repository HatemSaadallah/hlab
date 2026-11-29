use rlab_core::runs::record::RunRecord;
use rlab_core::types::RunKind;

use super::*;

const CARD: &str = "e0001-smoke";

fn save_run(root: &Path, run: &str, target: &str, started_ms: u64) -> RunRecord {
    let record = RunRecord {
        run: run.into(),
        card: CARD.into(),
        kind: RunKind::Full,
        target: target.into(),
        started_ms,
        job_id: Some("797791".into()),
        remote_dir: None,
        environment: serde_json::json!({
            "git_rev": "5a56541863b7e177ec43423d557491ef3eab61ac",
            "git_dirty": true,
            "gpu": "NVIDIA A100 80GB PCIe MIG 4g.40gb",
        }),
        config_hash: None,
        workflow_revision: 1,
    };
    record.save(root).unwrap();
    record
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let targets = "[targets.hpc-nour]\nlabel = \"Nour's HPC\"\nkind = \"slurm\"\nhost = \"hpc\"\n";
    std::fs::create_dir_all(dir.path().join("research")).unwrap();
    std::fs::write(dir.path().join("research/targets.toml"), targets).unwrap();
    dir
}

#[test]
fn runs_are_newest_first_with_their_target_and_state() {
    let dir = project();
    let root = dir.path();
    let older = save_run(root, "r1", "local", 1_000);
    std::fs::write(older.dir(root).join("exit_code"), "2\n").unwrap();
    save_run(root, "r2", "hpc-nour", 2_000);
    let view = runs_of(root, CARD, "Smoke run").unwrap();
    let ids: Vec<&str> = view.runs.iter().map(|run| run.run.as_str()).collect();
    assert_eq!(ids, vec!["r2", "r1"]);
    let hpc = &view.runs[0];
    assert_eq!(hpc.status, RunStatus::Running);
    assert_eq!(hpc.target_label.as_deref(), Some("Nour's HPC"));
    assert_eq!(hpc.target_kind.as_deref(), Some("Slurm cluster"));
    assert_eq!(hpc.kind, "Full run");
    assert_eq!(
        hpc.code_version.as_deref(),
        Some("5a56541 with uncommitted changes")
    );
    assert_eq!(hpc.ended, None);
    let failed = &view.runs[1];
    assert_eq!(failed.status, RunStatus::Failed);
    assert_eq!(failed.status_label, "Failed (exit 2)");
    assert!(failed.ended.is_some());
    assert_eq!(failed.folder, "research/experiments/e0001-smoke/runs/r1");
}

#[test]
fn a_run_with_metrics_has_tables_and_charts() {
    let dir = project();
    let root = dir.path();
    let run = save_run(root, "r4", "hpc-nour", 1_000);
    let metrics = "{\"step\": 0, \"epoch\": 0, \"lr\": 0.0}\n\
                   {\"step\": 40, \"epoch\": 1, \"lr\": 0.001, \"final/acc_l1\": 0.25, \"final/acc_l2\": 0.5}\n";
    std::fs::write(run.dir(root).join("metrics.jsonl"), metrics).unwrap();
    let card = &runs_of(root, CARD, "Smoke run").unwrap().runs[0];
    assert_eq!((card.metric_rows, card.epoch), (2, Some(1.0)));
    assert!(card.chartable);
    assert_eq!(card.metrics[0].layered[0].columns, vec!["l1", "l2"]);
    let charts = charts_of(root, CARD, "r4").unwrap().charts;
    assert_eq!(charts[0].title, "lr");
    assert_eq!(charts[0].x, vec![0.0, 40.0]);
}

#[test]
fn a_broken_metrics_file_is_reported_on_its_run() {
    let dir = project();
    let root = dir.path();
    let run = save_run(root, "r1", "local", 1_000);
    std::fs::write(
        run.dir(root).join("metrics.jsonl"),
        "not json\n{\"loss\": 1}\n",
    )
    .unwrap();
    let card = &runs_of(root, CARD, "Smoke run").unwrap().runs[0];
    let error = card.metrics_error.as_deref().unwrap();
    assert!(error.starts_with("Line 1 of the measurements"), "{error}");
    assert!(!error.contains(&root.display().to_string()), "{error}");
    assert!(card.metrics.is_empty());
}

#[test]
fn a_live_run_still_writing_its_last_line_shows_what_is_complete() {
    let dir = project();
    let root = dir.path();
    let run = save_run(root, "r1", "local", 1_000);
    let metrics = "{\"step\": 1, \"loss\": 2.0}\n{\"step\": 2, \"loss\": 1.5}\n{\"step\": 3, \"lo";
    std::fs::write(run.dir(root).join("metrics.jsonl"), metrics).unwrap();
    let card = &runs_of(root, CARD, "Smoke run").unwrap().runs[0];
    assert_eq!(card.metrics_error, None);
    assert_eq!(card.metric_rows, 2);
    assert!(card.chartable);
}

#[test]
fn only_the_cards_own_runs_can_be_opened() {
    let dir = project();
    save_run(dir.path(), "r1", "local", 1_000);
    assert!(run_folder(dir.path(), CARD, "r1").is_ok());
    let err = run_folder(dir.path(), CARD, "../../etc").unwrap_err();
    assert!(err.contains("is not one of"));
}

#[test]
fn a_run_from_before_its_substep_was_redone_says_its_results_no_longer_count() {
    use rlab_core::project::plan::{ChangeRecord, Proposal};
    let dir = project();
    let root = dir.path();
    save_run(root, "r1", "hpc-nour", 1_000);
    let mut newer = save_run(root, "r2", "hpc-nour", 2_000);
    newer.workflow_revision = 2;
    newer.save(root).unwrap();
    let proposal: Proposal = serde_json::from_value(serde_json::json!({
        "title": "T", "kind": "experiment",
        "phases": [{ "id": "main", "title": "Main", "substeps": [
            { "id": "smoke", "title": "Smoke", "kind": "run", "depends_on": [] }
        ]}]
    }))
    .unwrap();
    let manifest = WorkflowManifest {
        id: "workflow-x".into(),
        prompt: String::new(),
        proposal,
        tasks: [("smoke".to_string(), CARD.to_string())].into(),
        revision: 2,
        retired: Vec::new(),
        changes: [(
            "smoke".to_string(),
            ChangeRecord {
                revision: 2,
                change: ChangeKind::Redo,
                note: "notebooks".into(),
            },
        )]
        .into(),
    };
    let path = rlab_core::project::layout::workflow_path(root);
    rlab_core::util::fs::write_json(&path, &manifest).unwrap();
    let view = runs_of(root, CARD, "Smoke run").unwrap();
    assert_eq!(view.runs[0].workflow_revision, 2);
    assert_eq!(view.runs[0].superseded, None);
    assert_eq!(
        view.runs[1].superseded.as_deref(),
        Some(
            "From revision 1: this substep was redone in revision 2, so these results no longer count."
        )
    );
}
