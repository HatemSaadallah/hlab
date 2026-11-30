//! What a substep's status card says, from real cards in a temp project.

use std::fs;
use std::time::Instant;

use rlab_app::agents::state::AgentState;
use rlab_app::workspace::MAX_NUDGES;
use rlab_app::workspace::substep_status::{SubstepFacts, SubstepStatus, substep_status};
use rlab_core::project::Project;
use rlab_core::project::card::Card;

fn card(status: &str, gates: &str) -> Card {
    let dir = tempfile::tempdir().unwrap();
    let cards = dir.path().join(".rlab/cards");
    fs::create_dir_all(&cards).unwrap();
    let text = format!(
        "---\nid: e1\nkind: experiment\ntitle: E1\nplaybook: experiment\nstep: work\nstatus: {status}\n{gates}---\n"
    );
    fs::write(cards.join("e1.md"), text).unwrap();
    let project = Project::load(dir.path()).unwrap();
    project.card("e1").unwrap().clone()
}

fn facts(card: &Card, state: AgentState) -> SubstepFacts<'_> {
    SubstepFacts {
        card,
        state,
        running: false,
        check_running: false,
        worked_on: false,
        runs: Vec::new(),
        plan_review: false,
        prerequisites_pending: false,
        nudges: 0,
        queued_for: None,
        quiet_for: None,
    }
}

#[test]
fn a_done_substep_says_whether_it_passed_its_check() {
    let checked = card("done", "");
    let skipped = card("done", "gates:\n  G4: skipped\n");
    assert_eq!(
        substep_status(facts(&checked, AgentState::Stopped)),
        SubstepStatus::Done { checked: true }
    );
    assert_eq!(
        substep_status(facts(&skipped, AgentState::Stopped)),
        SubstepStatus::Done { checked: false }
    );
}

#[test]
fn a_substep_with_the_checker_is_being_checked_or_waiting() {
    let card = card("check", "");
    let mut running = facts(&card, AgentState::NotStarted);
    running.check_running = true;
    assert_eq!(substep_status(running), SubstepStatus::BeingChecked);
    assert_eq!(
        substep_status(facts(&card, AgentState::NotStarted)),
        SubstepStatus::WaitingForCheck
    );
}

#[test]
fn a_stopped_agent_that_worked_before_is_paused() {
    let card = card("implement", "");
    let mut worked = facts(&card, AgentState::NotStarted);
    worked.worked_on = true;
    assert_eq!(substep_status(worked), SubstepStatus::Paused);
    assert_eq!(
        substep_status(facts(&card, AgentState::NotStarted)),
        SubstepStatus::Agent(AgentState::NotStarted)
    );
}

#[test]
fn an_idle_agent_at_work_waits_for_its_runs_before_anything_else() {
    let card = card("plan", "");
    let mut waiting = facts(&card, AgentState::Idle);
    waiting.running = true;
    waiting.runs = vec!["r4".to_string()];
    waiting.nudges = MAX_NUDGES;
    assert_eq!(
        substep_status(waiting),
        SubstepStatus::WaitingForRuns(vec!["r4".to_string()])
    );
}

#[test]
fn an_idle_agent_whose_plan_is_being_reviewed_waits_for_it_not_for_the_researcher() {
    let card = card("implement", "");
    let mut waiting = facts(&card, AgentState::Idle);
    waiting.running = true;
    waiting.plan_review = true;
    waiting.nudges = MAX_NUDGES;
    assert_eq!(substep_status(waiting), SubstepStatus::WaitingForPlanReview);
}

#[test]
fn an_idle_agent_whose_prerequisites_have_not_passed_waits_for_them() {
    let card = card("implement", "");
    let mut waiting = facts(&card, AgentState::Idle);
    waiting.running = true;
    waiting.prerequisites_pending = true;
    waiting.nudges = MAX_NUDGES;
    assert_eq!(
        substep_status(waiting),
        SubstepStatus::WaitingOnPrerequisites
    );
}

#[test]
fn an_idle_agent_nudged_too_often_stopped_before_finishing() {
    let card = card("implement", "");
    let mut stopped = facts(&card, AgentState::Idle);
    stopped.running = true;
    stopped.nudges = MAX_NUDGES;
    assert_eq!(substep_status(stopped), SubstepStatus::StoppedEarly);
}

#[test]
fn a_running_agent_shows_its_own_state_even_on_a_done_substep() {
    let card = card("done", "");
    let state = AgentState::Working {
        activity: "Thinking".to_string(),
        since: Instant::now(),
    };
    let mut working = facts(&card, state.clone());
    working.running = true;
    assert_eq!(substep_status(working), SubstepStatus::Agent(state));
}

#[test]
fn a_substep_queued_for_long_is_pointed_out() {
    let card = card("implement", "");
    let mut queued = facts(&card, AgentState::Queued);
    queued.queued_for = Some(std::time::Duration::from_secs(5 * 60));
    assert_eq!(
        substep_status(queued),
        SubstepStatus::Agent(AgentState::Queued)
    );
    let mut long = facts(&card, AgentState::Queued);
    long.queued_for = Some(std::time::Duration::from_secs(42 * 60));
    assert_eq!(
        substep_status(long),
        SubstepStatus::QueuedLong { minutes: 42 }
    );
}

#[test]
fn a_working_agent_silent_for_long_is_pointed_out() {
    let card = card("implement", "");
    let working = || AgentState::Working {
        activity: "Running a command".to_string(),
        since: std::time::Instant::now(),
    };
    let mut quiet = facts(&card, working());
    quiet.running = true;
    quiet.quiet_for = Some(std::time::Duration::from_secs(25 * 60));
    assert_eq!(substep_status(quiet), SubstepStatus::Quiet { minutes: 25 });
    let mut busy = facts(&card, working());
    busy.running = true;
    busy.quiet_for = Some(std::time::Duration::from_secs(60));
    assert!(matches!(
        substep_status(busy),
        SubstepStatus::Agent(AgentState::Working { .. })
    ));
}
