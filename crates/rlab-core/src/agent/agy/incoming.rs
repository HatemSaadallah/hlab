//! Messages AGY sends on its own: requests to the client (permissions, question forms,
//! anything else) and `session/update` notifications.

use serde_json::Value;

use super::form::QuestionForm;
use super::protocol::{self, METHOD_NOT_FOUND};
use super::responses::handle_response;
use super::state::{AgyState, Waiting};
use super::tools::{self, PermissionAsk};
use crate::agent::protocol::{AgentEvent, PermissionRequest};

/// Translate one line from AGY, answering it right away where the studio has no say.
pub fn handle_message(message: &Value, state: &mut AgyState) -> Vec<AgentEvent> {
    let method = message.get("method").and_then(Value::as_str);
    let params = message.get("params").unwrap_or(&Value::Null);
    match (method, message.get("id")) {
        (Some(method @ ("session/request_permission" | "elicitation/create")), Some(id))
            if state.cancelling =>
        {
            cancelled(id, method, state)
        }
        (Some("session/request_permission"), Some(id)) => permission(id, params, state),
        (Some("elicitation/create"), Some(id)) => question(id, params, state),
        (Some(method), Some(id)) => unsupported(method, id, state),
        (Some("session/update"), None) => handle_update(&params["update"], state),
        (None, Some(id)) => handle_response(id, message, state),
        _ => Vec::new(),
    }
}

/// Requests Assay does not implement get "method not found" at once, so AGY never
/// waits on an answer that would not come.
fn unsupported(method: &str, id: &Value, state: &mut AgyState) -> Vec<AgentEvent> {
    let line = protocol::error_reply(
        id,
        METHOD_NOT_FOUND,
        &format!("Assay does not handle {method}"),
    );
    if let Err(err) = state.write_line(&line) {
        return state.write_failed(&format!("the reply to {method}"), &err);
    }
    vec![AgentEvent::Notice {
        text: format!("AGY asked for `{method}`, which Assay does not support; it was refused."),
        error: false,
    }]
}

fn permission(id: &Value, params: &Value, state: &mut AgyState) -> Vec<AgentEvent> {
    let ask = tools::parse_permission_request(String::new(), params);
    // Assay's own tools never need the researcher here: the studio tools among them
    // reach the studio through the bridge instead.
    if tools::rlab_tool(&ask.raw_name).is_some() {
        return auto_allow(id, &ask, state);
    }
    let PermissionAsk {
        request,
        allow_once,
        reject_once,
        ..
    } = ask;
    let waiting = Waiting::Permission {
        rpc_id: id.clone(),
        allow_once,
        reject_once,
    };
    let request_id = state.wait_for_studio("perm", waiting);
    vec![AgentEvent::Permission(PermissionRequest {
        request_id,
        ..request
    })]
}

fn auto_allow(id: &Value, ask: &PermissionAsk, state: &mut AgyState) -> Vec<AgentEvent> {
    let (line, notice) = match &ask.allow_once {
        Some(option) => (protocol::permission_selected(id, option, None), None),
        None => (
            protocol::permission_cancelled(id),
            Some(AgentEvent::Notice {
                text: format!(
                    "AGY offered no allow-once option for `{}`, so Assay cancelled the call.",
                    ask.raw_name
                ),
                error: true,
            }),
        ),
    };
    if let Err(err) = state.write_line(&line) {
        return state.write_failed(&format!("the approval for {}", ask.raw_name), &err);
    }
    notice.into_iter().collect()
}

fn question(id: &Value, params: &Value, state: &mut AgyState) -> Vec<AgentEvent> {
    let Some(form) = QuestionForm::parse(params) else {
        let line = protocol::elicitation_reply(id, "decline", None);
        if let Err(err) = state.write_line(&line) {
            return state.write_failed("the reply to a form", &err);
        }
        return vec![AgentEvent::Notice {
            text: "AGY asked for a form Assay cannot show; it was declined.".to_string(),
            error: true,
        }];
    };
    state
        .ask_form(id.clone(), form)
        .into_iter()
        .map(AgentEvent::Permission)
        .collect()
}

/// Requests from a turn being cancelled get "cancelled" at once, as ACP requires.
fn cancelled(id: &Value, method: &str, state: &mut AgyState) -> Vec<AgentEvent> {
    let line = if method == "elicitation/create" {
        protocol::elicitation_reply(id, "cancel", None)
    } else {
        protocol::permission_cancelled(id)
    };
    match state.write_line(&line) {
        Ok(()) => Vec::new(),
        Err(err) => state.write_failed(&format!("the reply to {method}"), &err),
    }
}

fn handle_update(update: &Value, state: &mut AgyState) -> Vec<AgentEvent> {
    if state.replaying {
        return Vec::new();
    }
    let kind = update["sessionUpdate"].as_str().unwrap_or_default();
    if kind == "agent_message_chunk" {
        if let Some(chunk) = update["content"]["text"].as_str() {
            state.text_buffer.push_str(chunk);
        }
        return Vec::new();
    }
    let Some(tool_event) = tools::parse_tool_update(update) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    if matches!(tool_event, AgentEvent::ToolUse { .. })
        && let Some(text_event) = state.take_buffered_text()
    {
        events.push(text_event);
    }
    events.push(tool_event);
    events
}
