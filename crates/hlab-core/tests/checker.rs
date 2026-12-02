use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use hlab_core::checker::run_check;
use hlab_core::project::card::Card;
use hlab_core::project::trace::{self, TraceKind};
use hlab_core::types::{Gate, GateState, Status};

const CARD: &str = "f0001-loader";

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A feature card waiting for review, checked by a script that prints `verdict`.
fn project_with_checker(status: &str, script_body: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let card = format!(
        "---\nid: {CARD}\nkind: feature\ntitle: Loader\nplaybook: feature\nstep: review\nstatus: {status}\n---\n"
    );
    write(root, &format!(".hlab/cards/{CARD}.md"), &card);
    write(
        root,
        &format!("research/features/{CARD}/criteria.md"),
        "- loads csv\n",
    );
    write(root, "check.sh", &format!("#!/bin/sh\n{script_body}\n"));
    std::fs::set_permissions(
        root.join("check.sh"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let config = "[checkers.script]\nbackend = \"command\"\ncommand = [\"./check.sh\"]\n";
    write(root, ".hlab/hlab.toml", config);
    dir
}

fn printing(json: &str) -> String {
    format!("cat <<'JSON'\n{json}\nJSON")
}

fn card(root: &Path) -> Card {
    Card::load(&root.join(format!(".hlab/cards/{CARD}.md"))).unwrap()
}

#[test]
fn passing_check_marks_the_card_done_and_binds_it() {
    let dir = project_with_checker(
        "check",
        &printing(r#"{"verdict":"pass","summary":"ok","findings":[]}"#),
    );
    let record = run_check(dir.path(), CARD).unwrap();
    assert!(record.passed);
    assert!(
        record
            .reviewed
            .contains_key(&format!("research/features/{CARD}/criteria.md"))
    );
    let card = card(dir.path());
    assert_eq!(card.meta.status, Status::Done);
    assert_eq!(card.meta.gates[&Gate::G4], GateState::Pass);
    assert!(card.meta.bound_hash.is_some());
    assert!(
        dir.path()
            .join(format!(".hlab/checks/{CARD}/001.md"))
            .exists()
    );
    let events = trace::read(&dir.path().join(format!(".hlab/traces/{CARD}.jsonl"))).unwrap();
    assert!(matches!(
        events.last().unwrap().kind,
        TraceKind::Verdict {
            number: 1,
            passed: true,
            ..
        }
    ));
}

#[test]
fn major_finding_sends_the_card_back_even_if_the_checker_says_pass() {
    let json = r#"{"verdict":"pass","summary":"mostly","findings":[{"severity":"major","file":"src/a.py","line":3,"message":"no test","suggested_fix":"add one"}]}"#;
    let dir = project_with_checker("check", &printing(json));
    let record = run_check(dir.path(), CARD).unwrap();
    assert!(!record.passed);
    let card = card(dir.path());
    assert_eq!(card.meta.status, Status::Implement);
    assert_eq!(card.meta.step, "lint");
    assert_eq!(card.meta.gates[&Gate::G4], GateState::Fail(1));
}

#[test]
fn a_verdict_on_a_card_that_changed_during_the_check_is_kept_but_not_applied() {
    // The card goes out of date (as a workflow revision would make it) while checked.
    let outdate = format!("sed -i 's/status: check/status: stale/' .hlab/cards/{CARD}.md");
    let pass = printing(r#"{"verdict":"pass","summary":"ok","findings":[]}"#);
    let dir = project_with_checker("check", &format!("{outdate}\n{pass}"));
    let refused = run_check(dir.path(), CARD).unwrap_err().to_string();
    assert!(
        refused.contains("changed while it was being checked"),
        "{refused}"
    );
    assert_eq!(card(dir.path()).meta.status, Status::Stale);
    assert!(
        hlab_core::checker::latest_record(dir.path(), CARD)
            .unwrap()
            .is_some()
    );
}

#[test]
fn checker_that_crashes_is_an_error_and_leaves_the_card_alone() {
    let dir = project_with_checker("check", "echo rate limited >&2; exit 3");
    assert!(run_check(dir.path(), CARD).is_err());
    assert_eq!(card(dir.path()).meta.status, Status::Check);
}

#[test]
fn card_not_waiting_for_review_is_refused() {
    let dir = project_with_checker("implement", &printing("{}"));
    assert!(run_check(dir.path(), CARD).is_err());
}

#[test]
fn verdicts_are_numbered_in_order() {
    let json = r#"{"verdict":"fail","summary":"no","findings":[]}"#;
    let dir = project_with_checker("check", &printing(json));
    run_check(dir.path(), CARD).unwrap();
    let mut card = card(dir.path());
    card.meta.status = Status::Check;
    write(
        dir.path(),
        &format!(".hlab/cards/{CARD}.md"),
        &card.render().unwrap(),
    );
    let second = run_check(dir.path(), CARD).unwrap();
    assert_eq!(second.number, 2);
}

#[test]
fn a_skipped_check_is_done_but_recorded_as_skipped_never_passed() {
    let dir = project_with_checker("check", "exit 1");
    hlab_core::checker::skip_check(dir.path(), CARD, "the checker ran out of usage").unwrap();
    let card = card(dir.path());
    assert_eq!(card.meta.status, Status::Done);
    assert_eq!(card.meta.gates[&Gate::G4], GateState::Skipped);
    let log = std::fs::read_to_string(dir.path().join("research/decision-log.md")).unwrap();
    assert!(log.contains("Skipped the independent check"));
    assert!(log.contains("because the checker ran out of usage"));
}

#[test]
fn only_a_card_waiting_for_its_check_can_skip_it() {
    let dir = project_with_checker("implement", "exit 1");
    assert!(hlab_core::checker::skip_check(dir.path(), CARD, "no reason").is_err());
}
