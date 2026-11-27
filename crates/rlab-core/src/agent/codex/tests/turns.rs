use std::sync::atomic::Ordering;

use serde_json::json;

use super::{Harness, methods};
use crate::agent::codex::state::TurnState;
use crate::agent::protocol::AgentEvent;

/// A harness whose first turn has been started and named `turn_1`.
fn running() -> Harness {
    let mut harness = Harness::with_thread();
    harness.state.send_user("First.".to_string()).unwrap();
    harness.answer(
        "turn/start",
        &json!({ "turn": { "id": "turn_1", "status": "inProgress" } }),
    );
    harness
}

fn complete(harness: &mut Harness, turn_id: &str) -> Vec<AgentEvent> {
    harness.notify(
        "turn/completed",
        &json!({ "threadId": "thr_1", "turn": { "id": turn_id, "status": "completed" } }),
    )
}

#[test]
fn prompts_sent_while_a_turn_is_starting_are_queued_not_steered() {
    let mut harness = Harness::with_thread();
    harness.state.send_user("First.".to_string()).unwrap();
    harness.state.send_user("Second.".to_string()).unwrap();
    let sent = harness.sent();
    assert_eq!(methods(&sent), vec!["turn/start"]);
    assert_eq!(sent[0]["params"]["input"][0]["text"], "First.");
    assert_eq!(harness.state.queued_prompts, ["Second."]);
}

#[test]
fn turn_start_response_names_the_turn_so_later_prompts_steer_it() {
    let mut harness = running();
    assert_eq!(
        harness.state.turn,
        TurnState::Running {
            turn_id: "turn_1".to_string()
        }
    );
    harness.state.send_user("Also log it.".to_string()).unwrap();
    let steer = harness.take_request("turn/steer");
    assert_eq!(steer["params"]["expectedTurnId"], "turn_1");
    assert_eq!(steer["params"]["input"][0]["text"], "Also log it.");
}

#[test]
fn queued_prompt_starts_the_next_turn_when_the_current_one_completes() {
    let mut harness = Harness::with_thread();
    harness.state.send_user("First.".to_string()).unwrap();
    harness.state.send_user("Second.".to_string()).unwrap();
    harness.notify(
        "turn/started",
        &json!({ "threadId": "thr_1", "turn": { "id": "turn_1" } }),
    );
    harness.sent();
    let events = complete(&mut harness, "turn_1");
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::TurnDone {
            is_error: false,
            ..
        }]
    ));
    let next = harness.take_request("turn/start");
    assert_eq!(next["params"]["input"][0]["text"], "Second.");
    assert!(harness.state.queued_prompts.is_empty());
}

#[test]
fn interrupt_while_starting_is_sent_once_the_turn_is_named() {
    let mut harness = Harness::with_thread();
    harness.state.send_user("First.".to_string()).unwrap();
    harness.state.interrupt().unwrap();
    let sent = harness.sent();
    assert_eq!(methods(&sent), vec!["turn/start"]);
    harness.state.handle_message(&json!({
        "jsonrpc": "2.0", "id": sent[0]["id"],
        "result": { "turn": { "id": "turn_1", "status": "inProgress" } }
    }));
    let interrupt = harness.take_request("turn/interrupt");
    assert_eq!(
        interrupt["params"],
        json!({ "threadId": "thr_1", "turnId": "turn_1" })
    );
}

#[test]
fn interrupt_of_a_running_turn_names_it_and_idle_sends_nothing() {
    let mut harness = running();
    harness.state.interrupt().unwrap();
    assert_eq!(
        harness.take_request("turn/interrupt")["params"]["turnId"],
        "turn_1"
    );

    complete(&mut harness, "turn_1");
    harness.state.interrupt().unwrap();
    assert!(harness.sent().is_empty());
}

#[test]
fn failed_steer_is_sent_again_as_a_new_turn() {
    let mut harness = running();
    harness.state.send_user("Late note.".to_string()).unwrap();
    let steer = harness.take_request("turn/steer");
    // The turn ends before Codex answers the steer, which then fails.
    complete(&mut harness, "turn_1");
    let events = harness.state.handle_message(&json!({
        "jsonrpc": "2.0", "id": steer["id"], "error": { "code": -32600, "message": "no active turn" }
    }));
    assert!(
        events.is_empty(),
        "a failed steer is not a failed turn: {events:?}"
    );
    let retry = harness.take_request("turn/start");
    assert_eq!(retry["params"]["input"][0]["text"], "Late note.");
}

#[test]
fn failed_interrupt_is_ignored() {
    let mut harness = running();
    harness.state.interrupt().unwrap();
    let interrupt = harness.take_request("turn/interrupt");
    let events = harness.state.handle_message(&json!({
        "jsonrpc": "2.0", "id": interrupt["id"], "error": { "code": -32600, "message": "turn finished" }
    }));
    assert!(events.is_empty());
}

#[test]
fn failed_model_list_does_not_end_a_turn() {
    let mut harness = Harness::new(&crate::agent::codex::test_config());
    harness.answer("initialize", &json!({}));
    let events = harness.fail("model/list", "offline");
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, AgentEvent::TurnDone { .. }))
    );
}

#[test]
fn failed_turn_start_ends_the_turn_and_frees_the_queue() {
    let mut harness = Harness::with_thread();
    harness.state.send_user("First.".to_string()).unwrap();
    harness.state.send_user("Second.".to_string()).unwrap();
    let events = harness.fail("turn/start", "invalid effort");
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::TurnDone { is_error: true, text, .. }] if text.contains("invalid effort")
    ));
    let next = harness.take_request("turn/start");
    assert_eq!(next["params"]["input"][0]["text"], "Second.");
}

#[test]
fn failed_turn_with_error_notification_ends_only_once() {
    let mut harness = running();
    let error = harness.notify(
        "error",
        &json!({ "error": { "message": "boom" }, "willRetry": false, "threadId": "thr_1", "turnId": "turn_1" }),
    );
    let done = harness.notify(
        "turn/completed",
        &json!({ "threadId": "thr_1", "turn": { "id": "turn_1", "status": "failed",
                 "error": { "message": "boom", "codexErrorInfo": null } } }),
    );
    let ends = error
        .iter()
        .chain(&done)
        .filter(|event| matches!(event, AgentEvent::TurnDone { .. }))
        .count();
    assert_eq!(ends, 1);
    assert_eq!(harness.state.turn, TurnState::Idle);
}

#[test]
fn set_model_applies_to_the_next_turn() {
    let mut harness = Harness::with_thread();
    harness.state.set_model(" gpt-6.0 ");
    harness.state.send_user("Go.".to_string()).unwrap();
    assert_eq!(
        harness.take_request("turn/start")["params"]["model"],
        "gpt-6.0"
    );
}

#[test]
fn late_start_response_for_an_ended_turn_does_not_name_the_next_one() {
    let mut harness = Harness::with_thread();
    harness.state.send_user("A.".to_string()).unwrap();
    let start_a = harness.take_request("turn/start");
    harness.state.send_user("B.".to_string()).unwrap();
    harness.notify(
        "turn/started",
        &json!({ "threadId": "thr_1", "turn": { "id": "turn_a" } }),
    );
    complete(&mut harness, "turn_a");
    let start_b = harness.take_request("turn/start");
    assert_eq!(start_b["params"]["input"][0]["text"], "B.");

    harness.state.handle_message(&json!({
        "jsonrpc": "2.0", "id": start_a["id"],
        "result": { "turn": { "id": "turn_a", "status": "inProgress" } }
    }));
    assert!(matches!(harness.state.turn, TurnState::Starting { .. }));
    harness.state.interrupt().unwrap();
    assert!(harness.sent().is_empty());
    harness.state.handle_message(&json!({
        "jsonrpc": "2.0", "id": start_b["id"],
        "result": { "turn": { "id": "turn_b", "status": "inProgress" } }
    }));
    assert_eq!(
        harness.take_request("turn/interrupt")["params"]["turnId"],
        "turn_b"
    );
}

#[test]
fn prompts_are_refused_once_the_writer_has_failed() {
    let mut harness = Harness::with_thread();
    harness.state.send_user("First.".to_string()).unwrap();
    harness.writer_broken.store(true, Ordering::SeqCst);
    // The turn is still starting, so this prompt would only have been queued.
    let refused = harness.state.send_user("Second.".to_string());
    assert_eq!(refused.unwrap_err().kind(), std::io::ErrorKind::BrokenPipe);
    assert!(harness.state.queued_prompts.is_empty());
}
