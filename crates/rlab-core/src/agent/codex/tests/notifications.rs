use serde_json::{Value, json};

use crate::agent::codex::models::ModelState;
use crate::agent::codex::notifications::NotificationMapper;
use crate::agent::protocol::{AgentEvent, LimitStatus, Usage};

fn map(mapper: &mut NotificationMapper, method: &str, params: Value) -> Vec<AgentEvent> {
    mapper.map(method, &params, &ModelState::default())
}

fn one(method: &str, params: Value) -> Vec<AgentEvent> {
    map(&mut NotificationMapper::default(), method, params)
}

fn completed(item: Value) -> Vec<AgentEvent> {
    one("item/completed", json!({ "item": item }))
}

fn turn_done_count(events: &[AgentEvent]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, AgentEvent::TurnDone { .. }))
        .count()
}

fn failed_turn(code: &str) -> Value {
    json!({
        "threadId": "thr_1",
        "turn": {
            "id": "t1",
            "status": "failed",
            "error": { "message": "Usage limit exceeded", "codexErrorInfo": code }
        }
    })
}

#[test]
fn command_item_starts_as_bash_and_completes_with_its_output() {
    let started = one(
        "item/started",
        json!({ "item": { "type": "commandExecution", "id": "c1", "command": "pytest -q" } }),
    );
    assert!(matches!(
        started.as_slice(),
        [AgentEvent::ToolUse { id, name, input, .. }]
            if id == "c1" && name == "Bash" && input["command"] == "pytest -q"
    ));
    let done = completed(json!({
        "type": "commandExecution", "id": "c1", "aggregatedOutput": "1 failed",
        "exitCode": 1, "status": "completed"
    }));
    assert!(matches!(
        done.as_slice(),
        [AgentEvent::ToolResult { tool_use_id, text, is_error: true, .. }]
            if tool_use_id == "c1" && text == "1 failed"
    ));
}

#[test]
fn agent_message_completion_becomes_text_and_empty_ones_are_dropped() {
    let msg = completed(json!({ "type": "agentMessage", "id": "m1", "text": "Done." }));
    assert!(matches!(
        msg.as_slice(),
        [AgentEvent::Text { uuid, text }] if uuid == "m1" && text == "Done."
    ));
    assert!(completed(json!({ "type": "agentMessage", "id": "m2", "text": "" })).is_empty());
}

#[test]
fn file_change_gives_one_result_per_path_and_marks_declined_as_error() {
    let started = one(
        "item/started",
        json!({ "item": { "type": "fileChange", "id": "f1", "changes": [{ "path": "a.py" }] } }),
    );
    assert!(matches!(
        started.as_slice(),
        [AgentEvent::ToolUse { name, input, .. }] if name == "Edit" && input["file_path"] == "a.py"
    ));
    let done = completed(json!({
        "type": "fileChange", "id": "f1", "status": "declined",
        "changes": [{ "path": "a.py" }, { "path": "b.py" }]
    }));
    let paths: Vec<_> = done
        .iter()
        .map(|event| match event {
            AgentEvent::ToolResult {
                file_path,
                is_error: true,
                ..
            } => file_path.clone(),
            other => panic!("expected failed ToolResult, got {other:?}"),
        })
        .collect();
    assert_eq!(
        paths,
        vec![Some("a.py".to_string()), Some("b.py".to_string())]
    );
}

#[test]
fn mcp_tool_call_is_named_by_server_and_reports_errors() {
    let started = one(
        "item/started",
        json!({ "item": {
            "type": "mcpToolCall", "id": "t1", "server": "rlab",
            "tool": "complete_step", "arguments": { "step": "impl" }
        } }),
    );
    assert!(matches!(
        started.as_slice(),
        [AgentEvent::ToolUse { name, input, .. }]
            if name == "mcp__rlab__complete_step" && input["step"] == "impl"
    ));
    let ok = completed(json!({
        "type": "mcpToolCall", "id": "t1", "status": "completed",
        "result": { "content": [{ "type": "text", "text": "step done" }] }
    }));
    assert!(matches!(
        ok.as_slice(),
        [AgentEvent::ToolResult { text, is_error: false, .. }] if text == "step done"
    ));
    let failed = completed(json!({
        "type": "mcpToolCall", "id": "t1", "status": "failed", "error": { "message": "gate failed" }
    }));
    assert!(matches!(
        failed.as_slice(),
        [AgentEvent::ToolResult { text, is_error: true, .. }] if text == "gate failed"
    ));
}

#[test]
fn dynamic_tool_call_uses_prefixed_name_and_success_flag() {
    let started = one(
        "item/started",
        json!({ "item": { "type": "dynamicToolCall", "id": "d1", "tool": "ask_user", "arguments": {} } }),
    );
    assert!(matches!(
        started.as_slice(),
        [AgentEvent::ToolUse { name, .. }] if name == "mcp__rlab__ask_user"
    ));
    let done = completed(json!({
        "type": "dynamicToolCall", "id": "d1", "status": "completed", "success": false,
        "contentItems": [{ "type": "inputText", "text": "declined" }]
    }));
    assert!(matches!(
        done.as_slice(),
        [AgentEvent::ToolResult { text, is_error: true, .. }] if text == "declined"
    ));
}

#[test]
fn rate_limit_notification_maps_primary_and_secondary_windows() {
    let params = json!({
        "rateLimits": {
            "primary": { "usedPercent": 60, "windowDurationMins": 300, "resetsAt": 1795800000 },
            "secondary": { "usedPercent": 100, "windowDurationMins": 10080, "resetsAt": 1796000000 },
            "rateLimitReachedType": "rate_limit_reached"
        }
    });
    let events = one("account/rateLimits/updated", params);
    let [AgentEvent::Usage(usage)] = events.as_slice() else {
        panic!("expected Usage, got {events:?}");
    };
    assert_eq!(usage.status, LimitStatus::Rejected);
    assert_eq!(usage.five_hour, Some(0.6));
    assert_eq!(usage.seven_day, Some(1.0));
    assert_eq!(usage.resets_at, 1_796_000_000);
}

#[test]
fn rate_limit_near_the_threshold_warns() {
    let params = json!({ "rateLimits": { "primary": { "usedPercent": 85, "resetsAt": 10 } } });
    let events = one("account/rateLimits/updated", params);
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::Usage(Usage {
            status: LimitStatus::Warning,
            resets_at: 10,
            ..
        })]
    ));
}

#[test]
fn retried_error_notification_produces_nothing() {
    let params = json!({
        "error": { "message": "stream disconnected" }, "willRetry": true,
        "threadId": "thr_1", "turnId": "t1"
    });
    assert!(one("error", params).is_empty());
}

#[test]
fn failed_turn_ends_once_and_uses_the_earlier_error_message() {
    let mut mapper = NotificationMapper::default();
    let error = map(
        &mut mapper,
        "error",
        json!({
            "error": { "message": "model overloaded" }, "willRetry": false,
            "threadId": "thr_1", "turnId": "t1"
        }),
    );
    assert!(error.is_empty());
    let done = map(
        &mut mapper,
        "turn/completed",
        json!({ "threadId": "thr_1", "turn": { "id": "t1", "status": "failed", "error": null } }),
    );
    assert_eq!(turn_done_count(&done), 1);
    assert!(matches!(
        done.as_slice(),
        [AgentEvent::TurnDone { is_error: true, text, .. }] if text == "model overloaded"
    ));
}

#[test]
fn error_outside_any_turn_is_shown_as_a_notice() {
    let params =
        json!({ "error": { "message": "auth expired" }, "willRetry": false, "turnId": "" });
    assert!(matches!(
        one("error", params).as_slice(),
        [AgentEvent::Notice { text, error: true }] if text.contains("auth expired")
    ));
}

#[test]
fn limit_failure_keeps_the_last_usage_snapshot() {
    let mut mapper = NotificationMapper::default();
    let snapshot = json!({ "rateLimits": {
        "primary": { "usedPercent": 97, "resetsAt": 1_795_800_000 },
        "secondary": { "usedPercent": 40, "resetsAt": 1_796_000_000 }
    } });
    map(&mut mapper, "account/rateLimits/updated", snapshot);
    let events = map(
        &mut mapper,
        "turn/completed",
        failed_turn("usageLimitExceeded"),
    );
    let usage = events
        .iter()
        .find_map(|event| match event {
            AgentEvent::Usage(usage) => Some(*usage),
            _ => None,
        })
        .expect("a Usage event");
    assert_eq!(usage.status, LimitStatus::Rejected);
    assert_eq!(usage.resets_at, 1_795_800_000);
    assert_eq!(usage.five_hour, Some(0.97));
    assert_eq!(usage.seven_day, Some(0.4));
    assert_eq!(turn_done_count(&events), 1);
}

#[test]
fn refused_model_names_it_and_suggests_the_account_default() {
    let models = ModelState {
        resolved: Some("gpt-6.2-astra".to_string()),
        account_default: Some("gpt-6.1-sol".to_string()),
    };
    let mut params = failed_turn("modelNotFound");
    params["turn"]["error"]["message"] = json!("model not found");
    let events = NotificationMapper::default().map("turn/completed", &params, &models);
    let [
        AgentEvent::TurnDone {
            is_error: true,
            text,
            ..
        },
    ] = events.as_slice()
    else {
        panic!("expected one failed TurnDone, got {events:?}");
    };
    assert!(text.contains("gpt-6.2-astra"), "{text}");
    assert!(text.contains("account default “gpt-6.1-sol”"), "{text}");
}
