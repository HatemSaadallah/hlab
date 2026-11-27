//! Requests Codex sends rlab (dynamic tool calls, approvals, questions) as studio
//! events, and the JSON-RPC replies once the researcher has answered.

use serde_json::{Map, Value, json};

use super::text_field;
use crate::agent::protocol::{AgentEvent, PermissionRequest};
use crate::agent::tools::{ASK_TOOL, ASK_USER_TOOL, prefixed_name};

/// What kind of server request a pending reply answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PendingKind {
    DynamicTool {
        tool_name: String,
    },
    CommandApproval,
    FileChangeApproval,
    /// Codex's own `request_user_input` tool; answers are keyed by question id.
    UserInput {
        question_ids: Vec<String>,
    },
    Elicitation,
    Unsupported {
        method: String,
    },
}

/// The JSON-RPC id to answer and what kind of answer it needs.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ServerReplyTarget {
    pub(super) rpc_id: Value,
    pub(super) kind: PendingKind,
}

/// How the studio resolved a request.
#[derive(Debug, Clone, Copy)]
pub(super) enum Resolution<'a> {
    /// Allowed, with the tool input as the studio filled it in (`answer`, `result`).
    Allow(&'a Value),
    Deny(&'a str),
    /// The studio does not handle this request kind at all.
    Decline(&'a str),
}

/// Turn a server request into the studio event to show and the reply target to keep.
pub(super) fn parse_server_request(
    rpc_id: Value,
    method: &str,
    params: &Value,
) -> (AgentEvent, ServerReplyTarget) {
    let fallback_id = rpc_id_string(&rpc_id);
    let (event, kind) = match method {
        "item/tool/call" => dynamic_tool_call(params, fallback_id),
        "item/commandExecution/requestApproval" => command_approval(params, fallback_id),
        "item/fileChange/requestApproval" => file_change_approval(params, fallback_id),
        "item/tool/requestUserInput" => user_input_request(params, fallback_id),
        "mcpServer/elicitation/request" => (
            unsupported_event(fallback_id, method),
            PendingKind::Elicitation,
        ),
        _ => (
            unsupported_event(fallback_id, method),
            PendingKind::Unsupported {
                method: method.to_string(),
            },
        ),
    };
    (event, ServerReplyTarget { rpc_id, kind })
}

/// The JSON-RPC reply line for a resolved request.
pub(super) fn reply(target: &ServerReplyTarget, resolution: Resolution) -> String {
    let rpc_id = &target.rpc_id;
    match (&target.kind, resolution) {
        (PendingKind::DynamicTool { tool_name }, Resolution::Allow(input)) => {
            dynamic_tool_response(rpc_id, &dynamic_tool_text(tool_name, input), true)
        }
        (PendingKind::DynamicTool { .. }, Resolution::Deny(message)) => {
            dynamic_tool_response(rpc_id, message, false)
        }
        (PendingKind::DynamicTool { .. }, Resolution::Decline(subtype)) => {
            unsupported_error_response(rpc_id, subtype)
        }
        (PendingKind::CommandApproval | PendingKind::FileChangeApproval, resolution) => {
            approval_response(rpc_id, matches!(resolution, Resolution::Allow(_)))
        }
        (PendingKind::UserInput { question_ids }, Resolution::Allow(input)) => {
            user_input_response(rpc_id, question_ids, answer_of(input))
        }
        (PendingKind::UserInput { .. }, _) => user_input_response(rpc_id, &[], ""),
        (PendingKind::Elicitation, _) => result_response(rpc_id, json!({ "action": "decline" })),
        (PendingKind::Unsupported { method }, _) => unsupported_error_response(rpc_id, method),
    }
}

fn dynamic_tool_call(params: &Value, fallback_id: String) -> (AgentEvent, PendingKind) {
    let request_id = id_or(&params["callId"], fallback_id);
    let bare_tool = text_field(&params["tool"]);
    let event = permission(
        request_id,
        prefixed_name(&bare_tool),
        &bare_tool,
        params["arguments"].clone(),
    );
    let kind = PendingKind::DynamicTool {
        tool_name: bare_tool,
    };
    (event, kind)
}

fn command_approval(params: &Value, fallback_id: String) -> (AgentEvent, PendingKind) {
    let approval_id = params.get("approvalId").filter(|id| id.is_string());
    let request_id = id_or(approval_id.unwrap_or(&params["itemId"]), fallback_id);
    let input = json!({
        "command": params["command"],
        "cwd": params["cwd"],
        "reason": params["reason"],
    });
    let event = permission(request_id, "Bash".to_string(), "Run command", input);
    (event, PendingKind::CommandApproval)
}

fn file_change_approval(params: &Value, fallback_id: String) -> (AgentEvent, PendingKind) {
    let request_id = id_or(&params["itemId"], fallback_id);
    let event = permission(request_id, "Edit".to_string(), "Edit files", params.clone());
    (event, PendingKind::FileChangeApproval)
}

/// Codex's built-in question tool goes through the same ask flow as `ask_user`. Several
/// questions are shown as one; a single question keeps its header and options.
fn user_input_request(params: &Value, fallback_id: String) -> (AgentEvent, PendingKind) {
    let request_id = id_or(&params["itemId"], fallback_id);
    let questions: &[Value] = params["questions"].as_array().map_or(&[], Vec::as_slice);
    let question_ids = questions.iter().map(|q| text_field(&q["id"])).collect();
    let joined = questions
        .iter()
        .map(|q| text_field(&q["question"]))
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut input = Map::new();
    input.insert("question".to_string(), json!(joined));
    if let [only] = questions {
        input.insert("header".to_string(), only["header"].clone());
        input.insert("options".to_string(), only["options"].clone());
    }
    let event = permission(
        request_id,
        ASK_USER_TOOL.to_string(),
        ASK_TOOL,
        Value::Object(input),
    );
    (event, PendingKind::UserInput { question_ids })
}

fn permission(request_id: String, tool_name: String, display: &str, input: Value) -> AgentEvent {
    AgentEvent::Permission(PermissionRequest {
        request_id,
        tool_name,
        display_name: display.to_string(),
        input,
    })
}

fn unsupported_event(request_id: String, method: &str) -> AgentEvent {
    AgentEvent::UnsupportedRequest {
        request_id,
        subtype: method.to_string(),
    }
}

/// The tool result text for an allowed dynamic tool call.
fn dynamic_tool_text(tool_name: &str, input: &Value) -> String {
    if tool_name != ASK_TOOL {
        return input["result"]
            .as_str()
            .map_or_else(|| input.to_string(), str::to_string);
    }
    let answer = answer_of(input);
    if answer.is_empty() {
        "The researcher did not give an answer.".to_string()
    } else {
        format!("The researcher answered: {answer}")
    }
}

fn answer_of(input: &Value) -> &str {
    input["answer"].as_str().unwrap_or_default().trim()
}

fn dynamic_tool_response(rpc_id: &Value, text: &str, success: bool) -> String {
    result_response(
        rpc_id,
        json!({
            "contentItems": [{ "type": "inputText", "text": text }],
            "success": success
        }),
    )
}

fn approval_response(rpc_id: &Value, accept: bool) -> String {
    let decision = if accept { "accept" } else { "decline" };
    result_response(rpc_id, json!({ "decision": decision }))
}

/// Every question gets the one answer; an empty answer (or a denial) answers nothing.
fn user_input_response(rpc_id: &Value, question_ids: &[String], answer: &str) -> String {
    let answers: Map<String, Value> = question_ids
        .iter()
        .filter(|_| !answer.is_empty())
        .map(|id| (id.clone(), json!({ "answers": [answer] })))
        .collect();
    result_response(rpc_id, json!({ "answers": answers }))
}

fn unsupported_error_response(rpc_id: &Value, method: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "error": { "code": -32601, "message": format!("rlab studio does not handle {method}") }
    })
    .to_string()
}

fn result_response(rpc_id: &Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": rpc_id, "result": result }).to_string()
}

/// A non-empty string id from `value`, or `fallback`.
fn id_or(value: &Value, fallback: String) -> String {
    value
        .as_str()
        .filter(|id| !id.is_empty())
        .map_or(fallback, str::to_string)
}

fn rpc_id_string(rpc_id: &Value) -> String {
    match rpc_id {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
