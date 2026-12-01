//! AGY's responses to the requests Assay sent, by what each request was for.

use serde_json::Value;

use super::protocol::{self, OpenMethod, RESOURCE_NOT_FOUND};
use super::state::{AgyState, Sent};
use crate::agent::protocol::AgentEvent;

/// A JSON-RPC error from AGY.
struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    fn from_response(message: &Value) -> Option<RpcError> {
        let error = message.get("error")?;
        Some(RpcError {
            code: error["code"].as_i64().unwrap_or_default(),
            message: error["message"]
                .as_str()
                .unwrap_or("AGY request failed")
                .to_string(),
        })
    }
}

pub fn handle_response(id: &Value, message: &Value, state: &mut AgyState) -> Vec<AgentEvent> {
    let Some(kind) = id.as_u64().and_then(|num| state.sent.remove(&num)) else {
        return vec![AgentEvent::Notice {
            text: format!("AGY answered request {id}, which Assay did not send."),
            error: true,
        }];
    };
    let result = message.get("result").unwrap_or(&Value::Null);
    let outcome = RpcError::from_response(message).map_or(Ok(result), Err);
    match kind {
        Sent::Initialize => initialized(outcome, state),
        Sent::Open { method, session_id } => opened(method, session_id, outcome, state),
        Sent::SetMode(mode) => mode_set(&mode, outcome),
        Sent::SetModel(model) => model_set(&model, outcome),
        Sent::Prompt => {
            state.cancelling = false;
            prompt_done(outcome, state)
        }
    }
}

fn initialized(outcome: Result<&Value, RpcError>, state: &mut AgyState) -> Vec<AgentEvent> {
    if let Err(err) = outcome {
        return open_failed(format!("AGY did not start: {}", err.message), state);
    }
    let saved = state.config.agy_session_id.clone();
    let method = if saved.is_some() {
        OpenMethod::Resume
    } else {
        OpenMethod::New
    };
    match state.open_session(method, saved) {
        Ok(()) => Vec::new(),
        Err(err) => state.write_failed("the conversation request", &err),
    }
}

fn opened(
    method: OpenMethod,
    requested: Option<String>,
    outcome: Result<&Value, RpcError>,
    state: &mut AgyState,
) -> Vec<AgentEvent> {
    state.replaying = false;
    match outcome {
        Ok(result) => session_ready(result, requested, state),
        Err(err) => open_error(method, requested, &err, state),
    }
}

/// Resume failed: try `session/load`, which tells a missing session apart from other
/// failures. Only a missing session starts a new conversation.
fn open_error(
    method: OpenMethod,
    requested: Option<String>,
    err: &RpcError,
    state: &mut AgyState,
) -> Vec<AgentEvent> {
    let saved = requested.unwrap_or_default();
    if method == OpenMethod::Resume && err.code != RESOURCE_NOT_FOUND {
        return match state.open_session(OpenMethod::Load, Some(saved)) {
            Ok(()) => Vec::new(),
            Err(write_err) => state.write_failed("the conversation request", &write_err),
        };
    }
    if method == OpenMethod::New || err.code != RESOURCE_NOT_FOUND {
        let text = if method == OpenMethod::New {
            format!("AGY could not start a conversation: {}", err.message)
        } else {
            format!(
                "AGY could not resume conversation {saved}: {}. Its id is kept; restart the \
                 session to try again.",
                err.message
            )
        };
        return open_failed(text, state);
    }
    start_fresh(&saved, err, state)
}

/// The saved conversation is gone: open a new one and tell the researcher why.
fn start_fresh(saved: &str, err: &RpcError, state: &mut AgyState) -> Vec<AgentEvent> {
    state.config.agy_session_id = None;
    let mut events = vec![AgentEvent::Notice {
        text: format!(
            "AGY no longer has conversation {saved} ({}), so this is a new conversation \
             without its history.",
            err.message
        ),
        error: true,
    }];
    if let Err(write_err) = state.open_session(OpenMethod::New, None) {
        events.extend(state.write_failed("the conversation request", &write_err));
    }
    events
}

fn open_failed(reason: String, state: &mut AgyState) -> Vec<AgentEvent> {
    state.open_error = Some(reason.clone());
    if state.queued_prompts.is_empty() {
        return vec![AgentEvent::Notice {
            text: reason,
            error: true,
        }];
    }
    state.fail_turn(reason)
}

/// A conversation is open: set its mode and model, then send what was queued.
fn session_ready(
    result: &Value,
    requested: Option<String>,
    state: &mut AgyState,
) -> Vec<AgentEvent> {
    // `agy` 1.5.18 echoes the id; ACP does not require it for resume and load.
    let Some(sid) = result["sessionId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(requested)
    else {
        return open_failed(
            "AGY opened a conversation without an id.".to_string(),
            state,
        );
    };
    state.session_id = Some(sid.clone());
    state.reported_tokens = crate::agent::tokens::agy_session_tokens(&sid);
    let current = result["models"]["currentModelId"]
        .as_str()
        .unwrap_or_default();
    let model = match configure_session(&sid, current, state) {
        Ok(model) => model,
        Err(err) => return state.write_failed("the session settings", &err),
    };
    let mut events = vec![AgentEvent::Init {
        session_id: sid,
        model,
        api_key_source: "antigravity".to_string(),
    }];
    if let Err(err) = state.flush_next_prompt() {
        events.extend(state.write_failed("the queued message", &err));
    }
    events
}

/// Ask AGY for the configured mode and model. Returns the model to report: the one AGY
/// says it uses, labelled with the requested one until AGY confirms the switch.
fn configure_session(sid: &str, current: &str, state: &mut AgyState) -> std::io::Result<String> {
    if let Some(mode) = protocol::mode_id(state.config.permission_mode) {
        state.request(Sent::SetMode(mode.to_string()), |id| {
            protocol::session_set_mode_request(id, sid, mode)
        })?;
    }
    let wanted = state
        .config
        .agy_model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty() && *m != current)
        .map(str::to_string);
    let Some(wanted) = wanted else {
        return Ok(current.to_string());
    };
    state.request(Sent::SetModel(wanted.clone()), |id| {
        protocol::session_set_model_request(id, sid, &wanted)
    })?;
    if current.is_empty() {
        return Ok(format!("{wanted} (requested)"));
    }
    Ok(format!("{current} (switching to {wanted})"))
}

fn mode_set(mode: &str, outcome: Result<&Value, RpcError>) -> Vec<AgentEvent> {
    match outcome {
        Ok(_) => Vec::new(),
        Err(err) => vec![AgentEvent::Notice {
            text: format!("AGY did not switch to `{mode}` mode: {}", err.message),
            error: true,
        }],
    }
}

fn model_set(model: &str, outcome: Result<&Value, RpcError>) -> Vec<AgentEvent> {
    let (text, error) = match outcome {
        Ok(_) => (format!("AGY now uses model {model}."), false),
        Err(err) => (
            format!("AGY did not switch to model {model}: {}", err.message),
            true,
        ),
    };
    vec![AgentEvent::Notice { text, error }]
}

fn prompt_done(outcome: Result<&Value, RpcError>, state: &mut AgyState) -> Vec<AgentEvent> {
    let result = match outcome {
        Ok(result) => result,
        Err(err) => return state.fail_turn(format!("AGY error: {}", err.message)),
    };
    state.active_prompt = None;
    let mut events: Vec<AgentEvent> = state.take_buffered_text().into_iter().collect();
    let quota = events.iter().find_map(|event| match event {
        AgentEvent::Text { text, .. } => super::quota::quota_event(text),
        _ => None,
    });
    events.extend(quota);
    if let Some(tokens) = crate::agent::tokens::parse_acp_usage(&result["usage"]) {
        state.reported_tokens.add(tokens);
        events.push(AgentEvent::Tokens(tokens));
    } else if let Some(sid) = state.session_id.as_deref() {
        let cumulative = crate::agent::tokens::agy_session_tokens(sid);
        let delta = cumulative.saturating_sub(state.reported_tokens);
        if !delta.is_empty() {
            state.reported_tokens = cumulative;
            events.push(AgentEvent::Tokens(delta));
        }
    }
    events.push(AgentEvent::TurnDone {
        is_error: false,
        text: String::new(),
        cost_usd: 0.0,
    });
    if let Err(err) = state.flush_next_prompt() {
        events.extend(state.write_failed("the queued message", &err));
    }
    events
}
