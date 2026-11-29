//! Opening, resuming and configuring conversations, and how turns end.

use super::*;

#[test]
fn completes_handshake_tool_and_turn() {
    let fake = start(
        r#"
initialize()
new_session()
mode = expect("session/set_mode", auto=())
assert mode["params"]["modeId"] == "accept-edits", mode
reply(mode, {})
model = expect("session/set_model", auto=())
assert model["params"]["modelId"] == "gemini-3.8-flash-high", model
reply(model, {})
prompt = expect("session/prompt")
update({"sessionUpdate": "tool_call", "toolCallId": "tc1", "name": "mcp_rlab_complete_step",
        "title": "Run mcp_rlab_complete_step", "rawInput": {"step": "work"}})
ask_permission(77, "mcp_rlab_complete_step")
outcome = answer_to(77)["result"]["outcome"]
assert outcome == {"outcome": "selected", "optionId": "allow"}, outcome
update({"sessionUpdate": "tool_call_update", "toolCallId": "tc1", "name": "mcp_rlab_complete_step",
        "status": "completed"})
say("All ")
say("done.")
reply(prompt, {"stopReason": "end_turn"})
"#,
        None,
        Some("gemini-3.8-flash-high"),
    );
    let mut fake = fake;
    fake.session.send_user("Start.").unwrap();
    let events = fake.until_turn_done();

    let model = events.iter().find_map(|e| match e {
        AgentEvent::Init { model, .. } => Some(model.clone()),
        _ => None,
    });
    assert_eq!(
        model.as_deref(),
        Some("gemini-4-neon-high (switching to gemini-3.8-flash-high)")
    );
    assert!(
        notices(&events).contains(&("AGY now uses model gemini-3.8-flash-high.".into(), false))
    );
    assert!(events.iter().any(
        |e| matches!(e, AgentEvent::ToolUse { name, .. } if name == "mcp__rlab__complete_step")
    ));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AgentEvent::Permission(_)))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::Text { text, .. } if text == "All done."))
    );
    assert_eq!(turn_error(&events), Some(false));
}

#[test]
fn resume_reports_the_id_agy_returns() {
    let fake = start(
        r#"
initialize()
msg = expect("session/resume")
assert msg["params"]["sessionId"] == "saved-1", msg
reply(msg, {"sessionId": "saved-1", "models": {"currentModelId": "gemini-4-neon-high"}})
# Stay up like AGY does, answering the session settings, until Assay closes stdin.
next_message()
"#,
        Some("saved-1"),
        None,
    );
    let events = fake.until(|e| matches!(e, AgentEvent::Init { .. }));
    assert_eq!(init_session_id(&events), Some("saved-1"));
}

#[test]
fn resume_without_a_session_id_keeps_the_requested_one() {
    let mut fake = start(
        r#"
initialize()
msg = expect("session/resume")
reply(msg, {})
prompt = expect("session/prompt")
assert prompt["params"]["sessionId"] == "saved-2", prompt
reply(prompt, {"stopReason": "end_turn"})
"#,
        Some("saved-2"),
        None,
    );
    fake.session.send_user("Go on.").unwrap();
    let events = fake.until_turn_done();
    assert_eq!(init_session_id(&events), Some("saved-2"));
    assert_eq!(turn_error(&events), Some(false));
}

#[test]
fn missing_saved_conversation_starts_a_new_one_and_says_so() {
    let fake = start(
        r#"
initialize()
fail(expect("session/resume"), -32603, "Failed to read session gone-1; retry, or load it with session/load")
fail(expect("session/load"), -32002, "Session not found: gone-1")
new_session("fresh-1")
# Stay up like AGY does, answering the session settings, until Assay closes stdin.
next_message()
"#,
        Some("gone-1"),
        None,
    );
    let events = fake.until(|e| matches!(e, AgentEvent::Init { .. }));
    assert_eq!(init_session_id(&events), Some("fresh-1"));
    let said = notices(&events);
    assert!(
        said.iter().any(|(text, error)| *error
            && text.contains("gone-1")
            && text.contains("new conversation")),
        "{said:?}"
    );
}

#[test]
fn other_resume_failures_keep_the_saved_conversation() {
    let mut fake = start(
        r#"
initialize()
fail(expect("session/resume"), -32603, "Failed to read session busy-1; retry")
fail(expect("session/load"), -32603, "disk is busy")
msg = next_message()
assert False, ("Assay must not start a new conversation", msg)
"#,
        Some("busy-1"),
        None,
    );
    let events = fake.until(|e| matches!(e, AgentEvent::Notice { .. }));
    let said = notices(&events);
    assert!(said[0].1 && said[0].0.contains("disk is busy"), "{said:?}");
    assert!(init_session_id(&events).is_none());
    let err = fake.session.send_user("Hello?").unwrap_err();
    assert!(err.to_string().contains("busy-1"), "{err}");
    fake.assert_quiet();
}

#[test]
fn failed_set_model_does_not_end_the_turn() {
    let mut fake = start(
        r#"
initialize()
new_session()
prompt = expect("session/prompt")
model = expect("session/set_model", auto=("session/set_mode",))
fail(model, -32602, "Unknown model ID: no-such-model")
say("Still here.")
reply(prompt, {"stopReason": "end_turn"})
"#,
        None,
        None,
    );
    fake.session.send_user("Start.").unwrap();
    fake.until(|e| matches!(e, AgentEvent::Init { .. }));
    fake.session.set_model("no-such-model").unwrap();
    let events = fake.until_turn_done();
    let said = notices(&events);
    assert!(
        said.iter()
            .any(|(text, error)| *error && text.contains("no-such-model"))
    );
    assert_eq!(turn_error(&events), Some(false));
}

#[test]
fn failed_turn_keeps_its_text_and_drops_queued_messages() {
    let mut fake = start(
        r#"
initialize()
new_session()
prompt = expect("session/prompt")
say("Partial answer")
fail(prompt, -32603, "quota exhausted")
msg = next_message()
assert False, ("queued prompt must not be sent", msg)
"#,
        None,
        None,
    );
    fake.session.send_user("First.").unwrap();
    fake.session.send_user("Second.").unwrap();
    let events = fake.until_turn_done();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::Text { text, .. } if text == "Partial answer"))
    );
    assert!(
        notices(&events)
            .iter()
            .any(|(text, _)| text.contains("1 queued message"))
    );
    assert_eq!(turn_error(&events), Some(true));
    fake.assert_quiet();
}
