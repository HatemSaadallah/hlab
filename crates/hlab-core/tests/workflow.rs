use std::path::Path;

use hlab_core::project::card::Card;
use hlab_core::project::trace::{self, TraceKind};
use hlab_core::types::{Gate, GateState, Status};
use hlab_core::workflow::{Refusal, complete_step};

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
    write(dir.path(), &format!(".hlab/cards/{CARD}.md"), &card);
    dir
}

fn experiment_file(root: &Path, name: &str, text: &str) {
    write(root, &format!("research/experiments/{CARD}/{name}"), text);
}

fn load_card(root: &Path) -> Card {
    Card::load(&root.join(format!(".hlab/cards/{CARD}.md"))).unwrap()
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
    let events = trace::read(&dir.path().join(format!(".hlab/traces/{CARD}.jsonl"))).unwrap();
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
        &format!(".hlab/cards/{CARD}.md"),
        &card.render().unwrap(),
    );
    let outcome = complete_step(dir.path(), CARD, "lint").unwrap();
    let Err(Refusal::GateFailed { gate, reasons }) = outcome else {
        panic!("expected G3 to fail, got {outcome:?}");
    };
    assert_eq!(gate, Some(Gate::G3));
    assert!(reasons[0].contains("config.yaml changed"));
    assert_eq!(
        load_card(dir.path()).meta.gates[&Gate::G3],
        GateState::Fail(1)
    );
}

#[test]
fn step_before_the_checker_hands_the_card_to_check() {
    let dir = project_on_step("lint");
    let advanced = complete_step(dir.path(), CARD, "lint").unwrap().unwrap();
    assert_eq!(advanced.status, Status::Check);
    assert_eq!(
        load_card(dir.path()).meta.gates[&Gate::G4],
        GateState::Pending
    );
}

#[test]
fn prereg_with_a_missing_planned_file_fails_the_gate() {
    let dir = project_on_step("prereg");
    experiment_file(dir.path(), "hypothesis.md", "Warmup lowers early loss.");
    let outcome = complete_step(dir.path(), CARD, "prereg").unwrap();
    let Err(Refusal::GateFailed { gate, reasons }) = outcome else {
        panic!("expected G1 to fail, got {outcome:?}");
    };
    assert_eq!(gate, Some(Gate::G1));
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("question.md is missing"))
    );
    assert_eq!(
        load_card(dir.path()).meta.gates[&Gate::G1],
        GateState::Fail(1)
    );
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
        "echo '{\"step\": 1, \"loss\": 1.0}' >> \"$HLAB_METRICS\"\n",
    );
    let run =
        hlab_core::runs::runner::start(dir.path(), CARD, "local", hlab_core::types::RunKind::Smoke)
            .unwrap();
    for _ in 0..100 {
        if run.local_state(dir.path()) != hlab_core::types::RunState::Running {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let advanced = complete_step(dir.path(), CARD, "smoke").unwrap().unwrap();
    assert_eq!(advanced.next_step, "run");
}

mod workflow_tasks {

    use hlab_core::project::plan::{self, MajorStep, Proposal, Substep};

    use hlab_core::types::{Kind, StepKind};
    use hlab_core::workflow::{Refusal, complete_step};

    fn substep(id: &str, depends_on: &[&str]) -> Substep {
        Substep {
            id: id.to_string(),
            title: format!("Do {id}"),
            kind: StepKind::Work,
            summary: String::new(),
            depends_on: depends_on.iter().map(|dep| dep.to_string()).collect(),
            produces: Vec::new(),
            tools: Vec::new(),
            ask: Vec::new(),
            gate: None,
            subagent: None,
            estimate_minutes: None,
        }
    }

    fn approved(dir: &std::path::Path) -> plan::WorkflowManifest {
        let planner = plan::start_planning(dir, "Prepare data, then train").unwrap();
        let proposal = Proposal {
            title: "Data then training".to_string(),
            kind: Kind::Feature,
            summary: String::new(),
            major_steps: vec![MajorStep {
                id: "main".to_string(),
                title: "Main".to_string(),
                summary: String::new(),
                substeps: vec![substep("data", &[]), substep("train", &["data"])],
            }],
        };
        let revision = plan::save_draft(dir, &planner.meta.id, &proposal).unwrap();
        plan::approve(dir, &planner.meta.id, &revision).unwrap()
    }

    /// One substep whose declared output is a folder, as a plan may write
    /// `presentation/assets/` for a set of figures.
    fn approved_with_folder_output(dir: &std::path::Path) -> String {
        let planner = plan::start_planning(dir, "Draw the figures").unwrap();
        let mut figures = substep("figures", &[]);
        figures.produces = vec!["presentation/assets/".to_string()];
        let proposal = Proposal {
            title: "Figures".to_string(),
            kind: Kind::Feature,
            summary: String::new(),
            major_steps: vec![MajorStep {
                id: "main".to_string(),
                title: "Main".to_string(),
                summary: String::new(),
                substeps: vec![figures],
            }],
        };
        let revision = plan::save_draft(dir, &planner.meta.id, &proposal).unwrap();
        let manifest = plan::approve(dir, &planner.meta.id, &revision).unwrap();
        manifest.tasks["figures"].clone()
    }

    #[test]
    fn an_empty_output_folder_does_not_count_as_produced() {
        let dir = tempfile::tempdir().unwrap();
        let task = approved_with_folder_output(dir.path());
        std::fs::create_dir_all(dir.path().join("presentation/assets")).unwrap();
        let outcome = complete_step(dir.path(), &task, "work").unwrap();
        assert_eq!(
            outcome,
            Err(Refusal::MissingFiles(vec![
                "presentation/assets/".to_string()
            ]))
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_checker_reviews_every_file_in_an_output_folder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = approved_with_folder_output(root);
        super::write(root, "presentation/assets/schematic.svg", "<svg/>");
        super::write(root, "presentation/assets/panels/fig6a.png", "png");
        assert!(complete_step(root, &task, "work").unwrap().is_ok());
        let verdict = r#"{"verdict":"pass","summary":"ok","findings":[]}"#;
        super::write(
            root,
            "check.sh",
            &format!("#!/bin/sh\ncat <<'JSON'\n{verdict}\nJSON\n"),
        );
        let script = root.join("check.sh");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let config = "[checkers.script]\nbackend = \"command\"\ncommand = [\"./check.sh\"]\n";
        let settings = hlab_core::project::layout::config_path(root);
        let existing = std::fs::read_to_string(&settings).unwrap_or_default();
        std::fs::write(&settings, format!("{existing}\n{config}")).unwrap();
        let record = hlab_core::checker::run_check(root, &task).unwrap();
        let reviewed: Vec<&str> = record.reviewed.keys().map(String::as_str).collect();
        assert_eq!(
            reviewed,
            [
                "presentation/assets/panels/fig6a.png",
                "presentation/assets/schematic.svg"
            ]
        );
        assert!(record.passed);
    }

    /// Finish a task's work and have a checker that always passes accept it.
    #[cfg(unix)]
    fn finish_and_pass(root: &std::path::Path, task: &str) {
        use std::os::unix::fs::PermissionsExt;
        assert!(complete_step(root, task, "work").unwrap().is_ok());
        let script = root.join("check.sh");
        if !script.exists() {
            let verdict = r#"{"verdict":"pass","summary":"ok","findings":[]}"#;
            super::write(
                root,
                "check.sh",
                &format!("#!/bin/sh\ncat <<'JSON'\n{verdict}\nJSON\n"),
            );
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let config = "[checkers.script]\nbackend = \"command\"\ncommand = [\"./check.sh\"]\n";
            let settings = hlab_core::project::layout::config_path(root);
            let existing = std::fs::read_to_string(&settings).unwrap_or_default();
            std::fs::write(&settings, format!("{existing}\n{config}")).unwrap();
        }
        assert!(hlab_core::checker::run_check(root, task).unwrap().passed);
    }

    #[cfg(unix)]
    #[test]
    fn a_reopened_substep_goes_back_to_work_and_must_be_checked_again() {
        use hlab_core::types::{Gate, GateState, Status};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let manifest = approved(root);
        let data = manifest.tasks["data"].clone();
        finish_and_pass(root, &data);
        let reopened =
            hlab_core::workflow::reopen(root, &data, "Use a 10% validation split").unwrap();
        assert_eq!(reopened.step, "work");
        assert!(reopened.built_on.is_empty());
        let card = super::Card::load(
            &hlab_core::project::layout::cards_dir(root).join(format!("{data}.md")),
        )
        .unwrap();
        assert_eq!(card.meta.status, Status::Implement);
        assert_eq!(card.meta.gates[&Gate::G4], GateState::Pending);
        assert_eq!(card.meta.bound_hash, None);
        let log = std::fs::read_to_string(root.join("research/decision-log.md")).unwrap();
        assert!(
            log.contains("Reopened it after it was done, to change: Use a 10% validation split")
        );
    }

    #[cfg(unix)]
    #[test]
    fn reopening_names_the_substeps_already_built_on_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let manifest = approved(root);
        finish_and_pass(root, &manifest.tasks["data"]);
        finish_and_pass(root, &manifest.tasks["train"]);
        let reopened =
            hlab_core::workflow::reopen(root, &manifest.tasks["data"], "Re-split").unwrap();
        assert_eq!(reopened.built_on, ["Do train"]);
    }

    #[test]
    fn only_a_done_substep_can_be_reopened() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = approved(dir.path());
        assert!(
            hlab_core::workflow::reopen(dir.path(), &manifest.tasks["data"], "Change it").is_err()
        );
    }

    #[test]
    fn a_task_cannot_finish_before_its_prerequisites_pass() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = approved(dir.path());
        let outcome = complete_step(dir.path(), &manifest.tasks["train"], "work").unwrap();
        assert_eq!(outcome, Err(Refusal::WaitingOn(vec!["data".to_string()])));
    }

    #[test]
    fn waiting_for_a_prerequisite_is_not_a_block() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = approved(dir.path());
        let refused =
            hlab_core::workflow::block(dir.path(), &manifest.tasks["train"], "waits on data")
                .unwrap_err()
                .to_string();
        assert!(refused.contains("end your turn"), "{refused}");
        assert!(hlab_core::workflow::block(dir.path(), &manifest.tasks["data"], "no data").is_ok());
    }

    #[test]
    fn a_task_without_prerequisites_can_finish_its_work() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = approved(dir.path());
        let outcome = complete_step(dir.path(), &manifest.tasks["data"], "work").unwrap();
        assert!(outcome.is_ok(), "{outcome:?}");
    }

    #[test]
    fn a_planner_cannot_complete_steps() {
        let dir = tempfile::tempdir().unwrap();
        let planner = plan::start_planning(dir.path(), "Plan something").unwrap();
        let outcome = complete_step(dir.path(), &planner.meta.id, "planning").unwrap();
        assert_eq!(outcome, Err(Refusal::PlanNotApproved));
    }

    #[test]
    fn abandoning_a_workflow_allows_a_new_plan() {
        let dir = tempfile::tempdir().unwrap();
        approved(dir.path());
        assert!(plan::start_planning(dir.path(), "Next idea").is_err());
        assert_eq!(plan::abandon_workflow(dir.path()).unwrap(), 2);
        assert!(plan::start_planning(dir.path(), "Next idea").is_ok());
    }
}

/// A card on a workflow-style playbook: one work step, then the independent check.
fn substep_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let card = format!(
        "---\nid: {CARD}\nkind: reproduce\ntitle: Warmup\nplaybook: substep\nstep: work\nstatus: implement\n---\n"
    );
    write(dir.path(), &format!(".hlab/cards/{CARD}.md"), &card);
    write(
        dir.path(),
        ".hlab/playbooks/substep.toml",
        "id = \"substep\"\ntitle = \"Substep\"\nsummary = \"One substep\"\n\n\
         [[steps]]\nid = \"work\"\ntitle = \"Work\"\nkind = \"work\"\nsummary = \"Do it\"\n\n\
         [[steps]]\nid = \"check\"\ntitle = \"Independent check\"\nkind = \"check\"\nsummary = \"Check it\"\n",
    );
    dir
}

#[test]
fn a_substep_whose_claims_do_not_hold_is_not_handed_to_the_checker() {
    let dir = substep_project();
    experiment_file(
        dir.path(),
        "result.md",
        "---\nclaims:\n  - metric: acc\n    agg: last\n    value: 0.9\n    tol: 0.01\n    run: r1\n---\n",
    );
    let refused = complete_step(dir.path(), CARD, "work")
        .unwrap()
        .unwrap_err();
    let Refusal::GateFailed { reasons, .. } = refused else {
        panic!("expected a failed gate, got {refused:?}");
    };
    assert!(
        reasons.iter().any(|reason| reason.contains("c1")),
        "{reasons:?}"
    );
}

#[test]
fn a_substep_that_states_no_claims_is_handed_to_the_checker() {
    let dir = substep_project();
    let advanced = complete_step(dir.path(), CARD, "work").unwrap().unwrap();
    assert_eq!(advanced.status, Status::Check);
}
