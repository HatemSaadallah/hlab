//! Requests that need the studio: permissions, questions, studio tool calls, and
//! requests Assay does not handle.

use serde_json::json;

use super::*;

/// Start a conversation and a turn; the script continues inside the turn.
fn in_turn(body: &str) -> Fake {
    let script =
        format!("initialize()\nnew = new_session()\nprompt = expect(\"session/prompt\")\n{body}");
    let mut fake = start(&script, None, None);
    fake.session.send_user("Start.").unwrap();
    fake
}

#[test]
fn unknown_agent_request_gets_method_not_found() {
    let fake = in_turn(
        r#"
send({"jsonrpc": "2.0", "id": 9, "method": "fs/read_text_file", "params": {"path": "/etc/hosts"}})
err = answer_to(9)["error"]
assert err["code"] == -32601, err
reply(prompt, {"stopReason": "end_turn"})
"#,
    );
    let events = fake.until_turn_done();
    assert_eq!(turn_error(&events), Some(false));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AgentEvent::UnsupportedRequest { .. }))
    );
}

#[test]
fn allow_picks_allow_once_not_allow_always() {
    let mut fake = in_turn(
        r#"
ask_permission(5, "run_command")
outcome = answer_to(5)["result"]["outcome"]
assert outcome == {"outcome": "selected", "optionId": "allow"}, outcome
reply(prompt, {"stopReason": "end_turn"})
"#,
    );
    let request = fake.permission();
    assert_eq!(request.tool_name, "Bash");
    fake.session
        .allow(&request.request_id, &request.input)
        .unwrap();
    assert_eq!(turn_error(&fake.until_turn_done()), Some(false));
}

#[test]
fn deny_picks_reject_once_and_carries_the_reason() {
    let mut fake = in_turn(
        r#"
ask_permission(6, "run_command")
outcome = answer_to(6)["result"]["outcome"]
assert outcome["optionId"] == "deny", outcome
assert outcome["_meta"]["rlab"]["message"] == "Not on the cluster.", outcome
reply(prompt, {"stopReason": "end_turn"})
"#,
    );
    let request = fake.permission();
    fake.session
        .deny(&request.request_id, "Not on the cluster.")
        .unwrap();
    assert_eq!(turn_error(&fake.until_turn_done()), Some(false));
    let again = fake.session.deny(&request.request_id, "twice");
    assert_eq!(again.unwrap_err().kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn rlab_tool_without_allow_once_is_cancelled_not_invented() {
    let fake = in_turn(
        r#"
ask_permission(7, "mcp_rlab_complete_step", [{"optionId": "always", "kind": "allow_always"}])
outcome = answer_to(7)["result"]["outcome"]
assert outcome == {"outcome": "cancelled"}, outcome
reply(prompt, {"stopReason": "end_turn"})
"#,
    );
    let events = fake.until_turn_done();
    assert!(
        notices(&events)
            .iter()
            .any(|(text, error)| *error && text.contains("allow-once"))
    );
}

#[test]
fn interrupt_answers_pending_permissions_as_cancelled() {
    let mut fake = in_turn(
        r#"
ask_permission(8, "run_command")
outcome = answer_to(8)["result"]["outcome"]
assert outcome == {"outcome": "cancelled"}, outcome
expect("session/cancel")
reply(prompt, {"stopReason": "cancelled"})
"#,
    );
    let request = fake.permission();
    fake.session.interrupt().unwrap();
    assert_eq!(turn_error(&fake.until_turn_done()), Some(false));
    assert!(
        fake.session
            .allow(&request.request_id, &request.input)
            .is_err()
    );
}

#[test]
fn agy_question_form_reaches_the_studio_and_returns_the_answer() {
    let mut fake = in_turn(
        r#"
send({"jsonrpc": "2.0", "id": "q1", "method": "elicitation/create", "params": {
    "sessionId": "s", "toolCallId": "call_1", "mode": "form", "message": "The agent has a question.",
    "requestedSchema": {"type": "object", "properties": {
        "q1": {"type": "string", "title": "Red or blue?",
               "oneOf": [{"const": "1", "title": "(Recommended) Red"}, {"const": "2", "title": "Blue"}]},
        "q1_other": {"type": "string", "title": "Other"}}}}})
result = answer_to("q1")["result"]
assert result == {"action": "accept", "content": {"q1_other": "green"}}, result
reply(prompt, {"stopReason": "end_turn"})
"#,
    );
    let request = fake.permission();
    assert_eq!(request.tool_name, ASK_USER_TOOL);
    assert_eq!(request.input["question"], "Red or blue?");
    let mut input = request.input.clone();
    input["answer"] = json!("green");
    fake.session.allow(&request.request_id, &input).unwrap();
    assert_eq!(turn_error(&fake.until_turn_done()), Some(false));
}

#[test]
fn studio_tool_call_through_the_bridge_gets_the_studio_result() {
    let mut fake = in_turn(
        r#"
env = {e["name"]: e["value"] for e in new["params"]["mcpServers"][0]["env"]}
assert env["RLAB_HOST"] == "agy", env
conn = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
conn.connect(env["RLAB_STUDIO_SOCKET"])
conn.sendall((json.dumps({"tool": "start_substep", "arguments": {"substep": "s1"}}) + "\n").encode())
answer = json.loads(conn.makefile().readline())
assert answer == {"outcome": "allowed", "input": {"substep": "s1", "result": "Started s1."}}, answer
reply(prompt, {"stopReason": "end_turn"})
"#,
    );
    let request = fake.permission();
    assert_eq!(request.tool_name, "mcp__rlab__start_substep");
    assert_eq!(request.input["substep"], "s1");
    let mut input = request.input.clone();
    input["result"] = json!("Started s1.");
    fake.session.allow(&request.request_id, &input).unwrap();
    assert_eq!(turn_error(&fake.until_turn_done()), Some(false));
}

#[test]
fn requests_arriving_after_interrupt_are_cancelled_without_the_studio() {
    let mut fake = in_turn(
        r#"
say("Working")
expect("session/cancel")
ask_permission(10, "run_command")
outcome = answer_to(10)["result"]["outcome"]
assert outcome == {"outcome": "cancelled"}, outcome
reply(prompt, {"stopReason": "cancelled"})
"#,
    );
    fake.until(|e| matches!(e, AgentEvent::Init { .. }));
    fake.session.interrupt().unwrap();
    let events = fake.until_turn_done();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AgentEvent::Permission(_)))
    );
    assert_eq!(turn_error(&events), Some(false));
}

#[test]
fn form_with_two_questions_asks_each_and_replies_once() {
    let mut fake = in_turn(
        r#"
send({"jsonrpc": "2.0", "id": "q2", "method": "elicitation/create", "params": {
    "sessionId": "s", "mode": "form", "message": "The agent has a question.",
    "requestedSchema": {"type": "object", "properties": {
        "q1": {"type": "string", "title": "Colour?"},
        "q1_other": {"type": "string"},
        "q2": {"type": "string", "title": "Size?",
               "oneOf": [{"const": "1", "title": "Small"}, {"const": "2", "title": "Large"}]},
        "q2_other": {"type": "string"}}}}})
result = answer_to("q2")["result"]
assert result == {"action": "accept", "content": {"q1_other": "blue", "q2": "2"}}, result
reply(prompt, {"stopReason": "end_turn"})
"#,
    );
    let events = fake.until(
        |e| matches!(e, AgentEvent::Permission(request) if request.input["question"] == "Size?"),
    );
    let asked: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::Permission(request) => Some(request.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 2);
    for (request, answer) in asked.iter().zip(["blue", "Large"]) {
        let mut input = request.input.clone();
        input["answer"] = json!(answer);
        fake.session.allow(&request.request_id, &input).unwrap();
    }
    assert_eq!(turn_error(&fake.until_turn_done()), Some(false));
}
