use serde_json::json;

use super::{Harness, methods};
use crate::agent::codex::test_config;
use crate::agent::protocol::AgentEvent;

fn model_list() -> serde_json::Value {
    json!({ "data": [
        { "id": "gpt-6.0", "isDefault": false },
        { "id": "gpt-6.1-sol", "isDefault": true }
    ] })
}

#[test]
fn initialize_is_followed_by_initialized_and_model_list() {
    let mut harness = Harness::new(&test_config());
    assert!(harness.answer("initialize", &json!({})).is_empty());
    let sent = harness.sent();
    assert_eq!(methods(&sent), vec!["initialized", "model/list"]);
    assert!(sent[0].get("id").is_none());
}

#[test]
fn a_role_with_skills_sets_codexs_extra_skill_root_before_listing_models() {
    let mut config = test_config();
    config.skills.dir = Some("/proj/.hlab/state/skills/substeps".into());
    let mut harness = Harness::new(&config);
    harness.answer("initialize", &json!({}));
    let sent = harness.sent();
    assert_eq!(methods(&sent), vec!["initialized", "skills/extraRoots/set"]);
    assert_eq!(
        sent[1]["params"]["extraRoots"],
        json!(["/proj/.hlab/state/skills/substeps/.agents/skills"])
    );
    let id = sent[1]["id"].clone();
    let events = harness
        .state
        .handle_message(&json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
    assert!(events.is_empty());
    harness.take_request("model/list");
}

#[test]
fn skills_codex_cannot_load_are_reported_and_the_session_still_starts() {
    let mut config = test_config();
    config.skills.dir = Some("/proj/.hlab/state/skills/lead".into());
    let mut harness = Harness::new(&config);
    harness.answer("initialize", &json!({}));
    let events = harness.fail("skills/extraRoots/set", "unknown method");
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::Notice { text, error: true }] if text.contains("unknown method")
    ));
    harness.take_request("model/list");
}

#[test]
fn thread_start_response_posts_init_and_sends_queued_prompts() {
    let mut harness = Harness::new(&test_config());
    harness.state.send_user("Begin.".to_string()).unwrap();
    harness.answer("initialize", &json!({}));
    harness.answer("model/list", &model_list());
    let events = harness.answer(
        "thread/start",
        &json!({ "thread": { "id": "thr_1" }, "model": "gpt-6.1-sol" }),
    );
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::Init { session_id, model, .. }] if session_id == "thr_1" && model == "gpt-6.1-sol"
    ));
    let turn = harness.take_request("turn/start");
    assert_eq!(turn["params"]["threadId"], "thr_1");
    assert_eq!(turn["params"]["input"][0]["text"], "Begin.");
    assert_eq!(turn["params"]["model"], "gpt-6.1-sol");
}

#[test]
fn unlisted_configured_model_switches_to_the_default_with_a_notice() {
    let mut config = test_config();
    config.codex_model = Some("gpt-6.2-astra".to_string());
    let mut harness = Harness::new(&config);
    harness.answer("initialize", &json!({}));
    let events = harness.answer("model/list", &model_list());
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::Notice { text, error: false }] if text.contains("gpt-6.2-astra")
    ));
    let start = harness.take_request("thread/start");
    assert_eq!(start["params"]["model"], "gpt-6.1-sol");
}

#[test]
fn listed_configured_model_is_used_quietly() {
    let mut config = test_config();
    config.codex_model = Some("gpt-6.0".to_string());
    let mut harness = Harness::new(&config);
    harness.answer("initialize", &json!({}));
    assert!(harness.answer("model/list", &model_list()).is_empty());
    assert_eq!(
        harness.take_request("thread/start")["params"]["model"],
        "gpt-6.0"
    );
}

#[test]
fn model_list_failure_starts_the_thread_without_a_model_and_says_so() {
    let mut harness = Harness::new(&test_config());
    harness.answer("initialize", &json!({}));
    let events = harness.fail("model/list", "not signed in");
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::Notice { text, .. }] if text.contains("not signed in")
    ));
    let start = harness.take_request("thread/start");
    assert!(start["params"].get("model").is_none());
}

#[test]
fn saved_thread_is_resumed_and_a_failed_resume_starts_a_new_one_with_a_notice() {
    let mut config = test_config();
    config.codex_thread_id = Some("thr_old".to_string());
    let mut harness = Harness::new(&config);
    harness.answer("initialize", &json!({}));
    harness.answer("model/list", &model_list());
    let resume = harness.take_request("thread/resume");
    assert_eq!(resume["params"]["threadId"], "thr_old");

    let id = resume["id"].clone();
    let events = harness.state.handle_message(&json!({
        "jsonrpc": "2.0", "id": id, "error": { "code": -32600, "message": "no rollout found" }
    }));
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::Notice { text, error: true }]
            if text.contains("no rollout found") && text.contains("new one")
    ));
    let start = harness.take_request("thread/start");
    assert!(start["params"].get("threadId").is_none());
}

#[test]
fn thread_response_without_an_id_is_a_handshake_failure() {
    let mut harness = Harness::new(&test_config());
    harness.state.send_user("Begin.".to_string()).unwrap();
    harness.answer("initialize", &json!({}));
    harness.answer("model/list", &model_list());
    let events = harness.answer("thread/start", &json!({ "thread": {} }));
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::TurnDone { is_error: true, text, .. }] if text.contains("without an id")
    ));
    assert_eq!(harness.state.thread_id, None);
    assert!(
        harness.sent().is_empty(),
        "no turn may start without a thread"
    );
}

#[test]
fn thread_start_failure_ends_the_waiting_turn_with_the_reason() {
    let mut harness = Harness::new(&test_config());
    harness.answer("initialize", &json!({}));
    harness.answer("model/list", &model_list());
    let events = harness.fail("thread/start", "sandbox unavailable");
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::TurnDone { is_error: true, text, .. }] if text.contains("sandbox unavailable")
    ));
}
