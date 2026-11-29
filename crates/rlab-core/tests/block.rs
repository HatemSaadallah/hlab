//! Reporting a card blocked: refused while its own runs are still going, since waiting
//! for runs is not a block.

use rlab_core::project::scaffold;
use rlab_core::runs::record::{self, RunRecord};
use rlab_core::types::{Kind, RunKind, Status};

fn card_with_run(exit_code: Option<i32>) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    scaffold::init(dir.path(), None).unwrap();
    let card = scaffold::new_card(dir.path(), Kind::Experiment, "Toy", None).unwrap();
    let run = RunRecord {
        run: "r3".to_string(),
        card: card.meta.id.clone(),
        kind: RunKind::Full,
        target: "local".to_string(),
        started_ms: record::now_ms(),
        job_id: None,
        remote_dir: None,
        environment: serde_json::Value::Null,
        config_hash: None,
        workflow_revision: 1,
    };
    run.save(dir.path()).unwrap();
    if let Some(code) = exit_code {
        std::fs::write(run.dir(dir.path()).join("exit_code"), code.to_string()).unwrap();
    }
    (dir, card.meta.id)
}

fn status(root: &std::path::Path, card: &str) -> Status {
    let project = rlab_core::project::Project::load(root).unwrap();
    project.card(card).unwrap().meta.status
}

#[test]
fn a_card_whose_runs_are_still_going_cannot_be_reported_blocked() {
    let (dir, card) = card_with_run(None);
    let refused = rlab_core::workflow::block(dir.path(), &card, "waiting for HPC slots")
        .unwrap_err()
        .to_string();
    assert!(refused.contains("r3"), "{refused}");
    assert!(refused.contains("end your turn"), "{refused}");
    assert_ne!(status(dir.path(), &card), Status::Blocked);
}

#[test]
fn a_card_whose_runs_have_ended_can_be_reported_blocked() {
    let (dir, card) = card_with_run(Some(1));
    rlab_core::workflow::block(dir.path(), &card, "the data is missing").unwrap();
    assert_eq!(status(dir.path(), &card), Status::Blocked);
}
