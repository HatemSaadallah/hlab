use std::path::Path;

use rlab_core::project::card::{Card, GateState, Status};
use rlab_core::project::trace::{self, TraceKind};
use rlab_core::workflow::{Refusal, complete_step};

const CARD: &str = "e0001-warmup";

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project_on_step(step: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let card = format!(
        "---\nid: {CARD}\nkind: experiment\ntitle: Warmup\nplaybook: experiment\nstep: {step}\nstatus: implement\n---\n"
    );
    write(dir.path(), &format!("research/cards/{CARD}.md"), &card);
    dir
}

fn experiment_file(root: &Path, name: &str, text: &str) {
    write(root, &format!("research/experiments/{CARD}/{name}"), text);
}

fn load_card(root: &Path) -> Card {
    Card::load(&root.join(format!("research/cards/{CARD}.md"))).unwrap()
}

#[test]
fn step_without_its_files_is_refused() {
    let dir = project_on_step("hypothesis");
    let outcome = complete_step(dir.path(), CARD, "hypothesis").unwrap();
    assert!(matches!(outcome, Err(Refusal::MissingFiles(files)) if files.len() == 1));
    assert_eq!(load_card(dir.path()).meta.step, "hypothesis");
}

#[test]
fn completed_step_moves_the_card_and_is_traced() {
    let dir = project_on_step("hypothesis");
    experiment_file(dir.path(), "hypothesis.md", "Warmup lowers early loss.");
    let advanced = complete_step(dir.path(), CARD, "hypothesis")
        .unwrap()
        .unwrap();
    assert_eq!(advanced.next_step, "baseline");
    assert_eq!(load_card(dir.path()).meta.step, "baseline");
    let events = trace::read(&dir.path().join(format!("research/traces/{CARD}.jsonl"))).unwrap();
    let kinds: Vec<_> = events
        .iter()
        .map(|e| (e.step.as_str(), e.kind.clone()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("hypothesis", TraceKind::StepDone),
            ("baseline", TraceKind::StepEntered)
        ]
    );
}

#[test]
fn agent_cannot_complete_the_checker_step() {
    let dir = project_on_step("review");
    let outcome = complete_step(dir.path(), CARD, "review").unwrap();
    assert_eq!(outcome, Err(Refusal::CheckerOnly));
}

#[test]
fn completing_a_step_the_card_is_not_on_is_refused() {
    let dir = project_on_step("config");
    let outcome = complete_step(dir.path(), CARD, "hypothesis").unwrap();
    assert_eq!(
        outcome,
        Err(Refusal::WrongStep {
            current: "config".into()
        })
    );
}

#[test]
fn prereg_freezes_the_plan_and_lint_catches_later_edits() {
    let dir = project_on_step("prereg");
    experiment_file(dir.path(), "question.md", "Does warmup help?");
    experiment_file(dir.path(), "hypothesis.md", "Warmup lowers early loss.");
    experiment_file(dir.path(), "baseline.md", "Constant learning rate.");
    experiment_file(dir.path(), "config.yaml", "seed: 1\n");
    experiment_file(dir.path(), "run.sh", "uv run python -m pkg.train\n");
    complete_step(dir.path(), CARD, "prereg").unwrap().unwrap();
    assert!(
        dir.path()
            .join(format!("research/experiments/{CARD}/run.lock"))
            .exists()
    );

    experiment_file(dir.path(), "config.yaml", "seed: 2\n");
    let mut card = load_card(dir.path());
    card.meta.step = "lint".into();
    write(
        dir.path(),
        &format!("research/cards/{CARD}.md"),
        &card.render().unwrap(),
    );
    let outcome = complete_step(dir.path(), CARD, "lint").unwrap();
    let Err(Refusal::GateFailed { gate, reasons }) = outcome else {
        panic!("expected G3 to fail, got {outcome:?}");
    };
    assert_eq!(gate, "G3");
    assert!(reasons[0].contains("config.yaml changed"));
    assert_eq!(load_card(dir.path()).meta.gates["G3"], GateState::Fail(1));
}

#[test]
fn step_before_the_checker_hands_the_card_to_check() {
    let dir = project_on_step("lint");
    let advanced = complete_step(dir.path(), CARD, "lint").unwrap().unwrap();
    assert_eq!(advanced.status, Status::Check);
    assert_eq!(load_card(dir.path()).meta.gates["G4"], GateState::Pending);
}

#[test]
fn prereg_with_a_missing_planned_file_fails_the_gate() {
    let dir = project_on_step("prereg");
    experiment_file(dir.path(), "hypothesis.md", "Warmup lowers early loss.");
    let outcome = complete_step(dir.path(), CARD, "prereg").unwrap();
    let Err(Refusal::GateFailed { gate, reasons }) = outcome else {
        panic!("expected G1 to fail, got {outcome:?}");
    };
    assert_eq!(gate, "G1");
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("question.md is missing"))
    );
    assert_eq!(load_card(dir.path()).meta.gates["G1"], GateState::Fail(1));
}

#[test]
fn smoke_step_needs_a_successful_smoke_run_with_metrics() {
    let dir = project_on_step("smoke");
    let refused = complete_step(dir.path(), CARD, "smoke").unwrap();
    assert!(
        matches!(refused, Err(Refusal::GateFailed { ref reasons, .. }) if reasons[0].contains("no successful smoke run"))
    );

    experiment_file(
        dir.path(),
        "run.sh",
        "echo '{\"step\": 1, \"loss\": 1.0}' >> \"$RLAB_METRICS\"\n",
    );
    let run =
        rlab_core::runs::runner::start(dir.path(), CARD, "local", rlab_core::runs::RunKind::Smoke)
            .unwrap();
    for _ in 0..100 {
        if run.local_state(dir.path()) != rlab_core::runs::RunState::Running {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let advanced = complete_step(dir.path(), CARD, "smoke").unwrap().unwrap();
    assert_eq!(advanced.next_step, "run");
}
