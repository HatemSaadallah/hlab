use serde_json::{Value, json};

use crate::agent::codex::server_requests::{
    PendingKind, Resolution, ServerReplyTarget, parse_server_request, reply,
};
use crate::agent::protocol::{AgentEvent, PermissionRequest};
use crate::agent::tools::{ASK_TOOL, ASK_USER_TOOL};

fn permission_of(event: AgentEvent) -> PermissionRequest {
    match event {
        AgentEvent::Permission(request) => request,
        other => panic!("expected Permission, got {other:?}"),
    }
}

fn reply_json(target: &ServerReplyTarget, resolution: Resolution) -> Value {
    serde_json::from_str(&reply(target, resolution)).unwrap()
}

#[test]
fn dynamic_tool_call_becomes_permission_request_with_prefixed_name() {
    let params = json!({
        "callId": "call_1",
        "threadId": "thr_1",
        "turnId": "turn_1",
        "tool": "ask_user",
        "arguments": { "question": "Which split?" }
    });
    let (event, target) = parse_server_request(json!(42), "item/tool/call", &params);
    let request = permission_of(event);
    assert_eq!(request.request_id, "call_1");
    assert_eq!(request.tool_name, ASK_USER_TOOL);
    assert_eq!(request.input["question"], "Which split?");
    assert_eq!(target.rpc_id, json!(42));
    assert_eq!(
        target.kind,
        PendingKind::DynamicTool {
            tool_name: ASK_TOOL.to_string()
        }
    );
}

#[test]
fn answered_ask_user_returns_the_answer_as_tool_text() {
    let (_, target) =
        parse_server_request(json!(7), "item/tool/call", &json!({ "tool": "ask_user" }));
    let answer = json!({ "question": "Seed?", "answer": " 42 " });
    let sent = reply_json(&target, Resolution::Allow(&answer));
    assert_eq!(sent["id"], 7);
    assert_eq!(sent["result"]["success"], true);
    assert_eq!(
        sent["result"]["contentItems"],
        json!([{ "type": "inputText", "text": "The researcher answered: 42" }])
    );
}

#[test]
fn ask_user_without_an_answer_says_so_instead_of_a_blank() {
    let (_, target) =
        parse_server_request(json!(7), "item/tool/call", &json!({ "tool": "ask_user" }));
    let sent = reply_json(&target, Resolution::Allow(&json!({ "answer": "" })));
    let text = sent["result"]["contentItems"][0]["text"].as_str().unwrap();
    assert_eq!(text, "The researcher did not give an answer.");
}

#[test]
fn denied_dynamic_tool_reports_failure_with_the_message() {
    let (_, target) = parse_server_request(
        json!(8),
        "item/tool/call",
        &json!({ "tool": "start_substep" }),
    );
    let sent = reply_json(&target, Resolution::Deny("The researcher declined this."));
    assert_eq!(sent["result"]["success"], false);
    assert_eq!(
        sent["result"]["contentItems"][0]["text"],
        "The researcher declined this."
    );
}

#[test]
fn command_approval_maps_to_bash_and_replies_accept_or_decline() {
    let params = json!({
        "itemId": "item_3",
        "approvalId": "appr_3",
        "command": "pip install torch",
        "cwd": "/proj",
        "reason": "needs network"
    });
    let (event, target) =
        parse_server_request(json!(9), "item/commandExecution/requestApproval", &params);
    let request = permission_of(event);
    assert_eq!(request.request_id, "appr_3");
    assert_eq!(request.tool_name, "Bash");
    assert_eq!(request.input["command"], "pip install torch");
    assert_eq!(request.input["reason"], "needs network");
    assert_eq!(target.kind, PendingKind::CommandApproval);

    let allowed = reply_json(&target, Resolution::Allow(&json!({})));
    assert_eq!(allowed["result"], json!({ "decision": "accept" }));
    let denied = reply_json(&target, Resolution::Deny("no"));
    assert_eq!(denied["result"], json!({ "decision": "decline" }));
}

#[test]
fn command_approval_without_approval_id_uses_the_item_id() {
    let params = json!({ "itemId": "item_4", "approvalId": null, "command": "ls" });
    let (event, _) =
        parse_server_request(json!(10), "item/commandExecution/requestApproval", &params);
    assert_eq!(permission_of(event).request_id, "item_4");
}

#[test]
fn file_change_approval_maps_to_edit_with_the_whole_request() {
    let params = json!({ "itemId": "fc_1", "reason": "write results" });
    let (event, target) =
        parse_server_request(json!(11), "item/fileChange/requestApproval", &params);
    let request = permission_of(event);
    assert_eq!(request.request_id, "fc_1");
    assert_eq!(request.tool_name, "Edit");
    assert_eq!(request.input, params);
    let allowed = reply_json(&target, Resolution::Allow(&params));
    assert_eq!(allowed["result"]["decision"], "accept");
}

#[test]
fn elicitation_is_declined_whatever_the_studio_answers() {
    let (event, target) =
        parse_server_request(json!(12), "mcpServer/elicitation/request", &json!({}));
    assert!(matches!(
        event,
        AgentEvent::UnsupportedRequest { ref subtype, .. } if subtype == "mcpServer/elicitation/request"
    ));
    for resolution in [
        Resolution::Allow(&json!({})),
        Resolution::Decline("mcpServer/elicitation/request"),
    ] {
        assert_eq!(
            reply_json(&target, resolution)["result"],
            json!({ "action": "decline" })
        );
    }
}

#[test]
fn unknown_server_request_gets_a_json_rpc_error_reply() {
    let (event, target) = parse_server_request(
        json!("req-1"),
        "account/chatgptAuthTokens/refresh",
        &json!({}),
    );
    let AgentEvent::UnsupportedRequest {
        request_id,
        subtype,
    } = event
    else {
        panic!("expected UnsupportedRequest");
    };
    assert_eq!(request_id, "req-1");
    assert_eq!(subtype, "account/chatgptAuthTokens/refresh");
    let sent = reply_json(&target, Resolution::Decline(&subtype));
    assert_eq!(sent["id"], "req-1");
    assert_eq!(sent["error"]["code"], -32601);
    assert!(sent.get("result").is_none());
}
