//! JSON-RPC 2.0 protocol helpers for `codex app-server`: building client requests and
//! responses, and translating server notifications and requests into [`AgentEvent`]s.

use serde_json::{Map, Value, json};

use crate::agent::LEAD_ID;
use crate::agent::protocol::{AgentEvent, LimitStatus, PermissionRequest, Usage};
use crate::agent::session::SessionConfig;
use crate::agent::tools::{codex_dynamic_tools, prefixed_name};
use crate::types::{Effort, PermissionMode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingKind {
    DynamicTool { tool_name: String },
    CommandApproval,
    FileChangeApproval,
    Elicitation,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServerReplyTarget {
    pub rpc_id: Value,
    pub kind: PendingKind,
}

pub fn initialize_request(id: u64) -> String {
    rpc_request(
        id,
        "initialize",
        json!({
            "clientInfo": { "name": "rlab", "version": env!("CARGO_PKG_VERSION") },
            "capabilities": { "experimentalApi": true }
        }),
    )
}

pub fn initialized_notification() -> String {
    json!({ "jsonrpc": "2.0", "method": "initialized" }).to_string()
}

pub fn model_list_request(id: u64) -> String {
    rpc_request(id, "model/list", json!({}))
}

/// Pick the account's default visible model from a `model/list` result, falling back to
/// the first visible model if none is marked default.
pub fn default_model_from_list(result: &Value) -> Option<String> {
    let models = result.get("data")?.as_array()?;
    let visible = |model: &&Value| !model["hidden"].as_bool().unwrap_or(false);
    let id_of = |model: &Value| {
        model["id"]
            .as_str()
            .or_else(|| model["model"].as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    models
        .iter()
        .filter(visible)
        .find(|model| model["isDefault"].as_bool().unwrap_or(false))
        .and_then(id_of)
        .or_else(|| models.iter().filter(visible).find_map(id_of))
}

pub fn thread_start_request(id: u64, config: &SessionConfig, model: Option<&str>) -> String {
    let mut params = common_thread_params(config, model);
    let is_lead = config.card_id == LEAD_ID;
    params.insert(
        "dynamicTools".to_string(),
        Value::Array(codex_dynamic_tools(is_lead)),
    );
    rpc_request(id, "thread/start", Value::Object(params))
}

pub fn thread_resume_request(
    id: u64,
    thread_id: &str,
    config: &SessionConfig,
    model: Option<&str>,
) -> String {
    let mut params = common_thread_params(config, model);
    params.insert("threadId".to_string(), json!(thread_id));
    rpc_request(id, "thread/resume", Value::Object(params))
}

fn common_thread_params(config: &SessionConfig, model: Option<&str>) -> Map<String, Value> {
    let approval = match config.permission_mode {
        PermissionMode::BypassPermissions => "never",
        PermissionMode::Ask => "untrusted",
        PermissionMode::AcceptEdits | PermissionMode::Plan => "on-request",
    };
    let sandbox = match config.permission_mode {
        PermissionMode::Plan => "read-only",
        _ => "workspace-write",
    };
    let mut params = Map::new();
    params.insert("cwd".to_string(), json!(config.project));
    params.insert("approvalPolicy".to_string(), json!(approval));
    params.insert("sandbox".to_string(), json!(sandbox));
    params.insert(
        "developerInstructions".to_string(),
        json!(codex_instructions(&config.system_prompt)),
    );
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        params.insert("model".to_string(), json!(model));
    }
    params
}

fn codex_instructions(system_prompt: &str) -> String {
    format!(
        "{system_prompt}\n\n## Tool names in Codex\n\
         Where instructions above name `mcp__rlab__<tool>`, call the matching `<tool>` \
         tool (`ask_user` and any lead studio actions are provided directly; other tools \
         come from the `rlab` MCP server)."
    )
}

pub fn turn_start_request(
    id: u64,
    thread_id: &str,
    text: &str,
    effort: Effort,
    model: Option<&str>,
) -> String {
    let mut params = Map::new();
    params.insert("threadId".to_string(), json!(thread_id));
    params.insert("input".to_string(), json!([{ "type": "text", "text": text }]));
    if let Some(effort) = effort.flag() {
        params.insert("effort".to_string(), json!(effort));
    }
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        params.insert("model".to_string(), json!(model));
    }
    rpc_request(id, "turn/start", Value::Object(params))
}

pub fn turn_steer_request(
    id: u64,
    thread_id: &str,
    expected_turn_id: &str,
    text: &str,
) -> String {
    rpc_request(
        id,
        "turn/steer",
        json!({
            "threadId": thread_id,
            "expectedTurnId": expected_turn_id,
            "input": [{ "type": "text", "text": text }]
        }),
    )
}

pub fn turn_interrupt_request(id: u64, thread_id: &str, turn_id: &str) -> String {
    rpc_request(
        id,
        "turn/interrupt",
        json!({ "threadId": thread_id, "turnId": turn_id }),
    )
}

pub fn dynamic_tool_response(rpc_id: &Value, text: &str, success: bool) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "result": {
            "contentItems": [{ "type": "inputText", "text": text }],
            "success": success
        }
    })
    .to_string()
}

pub fn approval_response(rpc_id: &Value, accept: bool) -> String {
    let decision = if accept { "accept" } else { "decline" };
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "result": { "decision": decision }
    })
    .to_string()
}

pub fn elicitation_decline(rpc_id: &Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "result": { "action": "decline" }
    })
    .to_string()
}

pub fn unsupported_error_response(rpc_id: &Value, method: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "error": { "code": -32601, "message": format!("rlab studio does not handle {method}") }
    })
    .to_string()
}

fn rpc_request(id: u64, method: &str, params: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params
    })
    .to_string()
}

pub fn parse_notification(method: &str, params: &Value) -> Vec<AgentEvent> {
    match method {
        "item/started" => item_started(&params["item"]),
        "item/completed" => item_completed(&params["item"]),
        "turn/completed" => turn_completed(&params["turn"]),
        "account/rateLimits/updated" => rate_limits(&params["rateLimits"]),
        "error" if !params["willRetry"].as_bool().unwrap_or(false) => {
            let text = string(&params["error"]["message"]);
            if text.is_empty() {
                Vec::new()
            } else {
                vec![AgentEvent::TurnDone {
                    is_error: true,
                    text,
                    cost_usd: 0.0,
                }]
            }
        }
        _ => Vec::new(),
    }
}

pub fn parse_server_request(
    rpc_id: Value,
    method: &str,
    params: &Value,
) -> (AgentEvent, ServerReplyTarget) {
    let fallback_id = rpc_id_string(&rpc_id);
    match method {
        "item/tool/call" => {
            let request_id = params["callId"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map_or(fallback_id, str::to_string);
            let bare_tool = string(&params["tool"]);
            let tool_name = prefixed_name(&bare_tool);
            let event = AgentEvent::Permission(PermissionRequest {
                request_id,
                tool_name,
                display_name: bare_tool.clone(),
                input: params["arguments"].clone(),
            });
            let target = ServerReplyTarget {
                rpc_id,
                kind: PendingKind::DynamicTool {
                    tool_name: bare_tool,
                },
            };
            (event, target)
        }
        "item/commandExecution/requestApproval" => {
            let request_id = params["approvalId"]
                .as_str()
                .or_else(|| params["itemId"].as_str())
                .filter(|id| !id.is_empty())
                .map_or(fallback_id, str::to_string);
            let event = AgentEvent::Permission(PermissionRequest {
                request_id,
                tool_name: "Bash".to_string(),
                display_name: "Run command".to_string(),
                input: json!({
                    "command": params["command"],
                    "cwd": params["cwd"],
                    "reason": params["reason"],
                }),
            });
            (
                event,
                ServerReplyTarget {
                    rpc_id,
                    kind: PendingKind::CommandApproval,
                },
            )
        }
        "item/fileChange/requestApproval" => {
            let request_id = params["itemId"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map_or(fallback_id, str::to_string);
            let event = AgentEvent::Permission(PermissionRequest {
                request_id,
                tool_name: "Edit".to_string(),
                display_name: "Edit files".to_string(),
                input: params.clone(),
            });
            (
                event,
                ServerReplyTarget {
                    rpc_id,
                    kind: PendingKind::FileChangeApproval,
                },
            )
        }
        "mcpServer/elicitation/request" => (
            AgentEvent::UnsupportedRequest {
                request_id: fallback_id,
                subtype: method.to_string(),
            },
            ServerReplyTarget {
                rpc_id,
                kind: PendingKind::Elicitation,
            },
        ),
        _ => (
            AgentEvent::UnsupportedRequest {
                request_id: fallback_id,
                subtype: method.to_string(),
            },
            ServerReplyTarget {
                rpc_id,
                kind: PendingKind::Unsupported,
            },
        ),
    }
}

fn item_started(item: &Value) -> Vec<AgentEvent> {
    let id = string(&item["id"]);
    let kind = item["type"].as_str().unwrap_or_default();
    let event = match kind {
        "commandExecution" => AgentEvent::ToolUse {
            uuid: id.clone(),
            id,
            name: "Bash".to_string(),
            input: json!({ "command": string(&item["command"]) }),
            parent: None,
        },
        "fileChange" => {
            let path = first_changed_path(item).unwrap_or_default();
            AgentEvent::ToolUse {
                uuid: id.clone(),
                id,
                name: "Edit".to_string(),
                input: json!({ "file_path": path }),
                parent: None,
            }
        }
        "mcpToolCall" => {
            let server = string(&item["server"]);
            let tool = string(&item["tool"]);
            let name = if server.is_empty() {
                tool
            } else {
                format!("mcp__{server}__{tool}")
            };
            AgentEvent::ToolUse {
                uuid: id.clone(),
                id,
                name,
                input: item["arguments"].clone(),
                parent: None,
            }
        }
        "dynamicToolCall" => AgentEvent::ToolUse {
            uuid: id.clone(),
            id,
            name: prefixed_name(&string(&item["tool"])),
            input: item["arguments"].clone(),
            parent: None,
        },
        "webSearch" => AgentEvent::ToolUse {
            uuid: id.clone(),
            id,
            name: "WebSearch".to_string(),
            input: json!({ "query": string(&item["query"]) }),
            parent: None,
        },
        _ => return Vec::new(),
    };
    vec![event]
}

fn item_completed(item: &Value) -> Vec<AgentEvent> {
    let id = string(&item["id"]);
    let kind = item["type"].as_str().unwrap_or_default();
    match kind {
        "agentMessage" => {
            let text = string(&item["text"]);
            if text.is_empty() {
                Vec::new()
            } else {
                vec![AgentEvent::Text { uuid: id, text }]
            }
        }
        "commandExecution" => {
            let failed = item["status"] == "failed"
                || item["exitCode"].as_i64().is_some_and(|code| code != 0);
            vec![AgentEvent::ToolResult {
                tool_use_id: id,
                text: string(&item["aggregatedOutput"]),
                is_error: failed,
                file_path: None,
            }]
        }
        "fileChange" => {
            let failed = item["status"] == "failed" || item["status"] == "declined";
            let paths = changed_paths(item);
            if paths.is_empty() {
                vec![AgentEvent::ToolResult {
                    tool_use_id: id,
                    text: String::new(),
                    is_error: failed,
                    file_path: None,
                }]
            } else {
                paths
                    .into_iter()
                    .map(|path| AgentEvent::ToolResult {
                        tool_use_id: id.clone(),
                        text: path.clone(),
                        is_error: failed,
                        file_path: Some(path),
                    })
                    .collect()
            }
        }
        "mcpToolCall" => {
            let error = item["error"]["message"].as_str().map(str::to_string);
            let is_error = item["status"] == "failed" || error.is_some();
            let text = error.unwrap_or_else(|| content_items_text(&item["result"]["content"]));
            vec![AgentEvent::ToolResult {
                tool_use_id: id,
                text,
                is_error,
                file_path: None,
            }]
        }
        "dynamicToolCall" => {
            let is_error = item["status"] == "failed" || item["success"].as_bool() == Some(false);
            let text = content_items_text(&item["contentItems"]);
            vec![AgentEvent::ToolResult {
                tool_use_id: id,
                text,
                is_error,
                file_path: None,
            }]
        }
        "webSearch" => vec![AgentEvent::ToolResult {
            tool_use_id: id,
            text: string(&item["query"]),
            is_error: false,
            file_path: None,
        }],
        _ => Vec::new(),
    }
}

fn turn_completed(turn: &Value) -> Vec<AgentEvent> {
    let status = turn["status"].as_str().unwrap_or_default();
    let is_error = status == "failed";
    let error = &turn["error"];
    let text = string(&error["message"]);
    let code = error["codexErrorInfo"].as_str().unwrap_or_default();
    let mut events = Vec::new();
    if matches!(
        code,
        "usageLimitExceeded" | "rateLimitExceeded" | "sessionBudgetExceeded"
    ) {
        events.push(AgentEvent::Usage(Usage {
            status: LimitStatus::Rejected,
            resets_at: 0,
            five_hour: None,
            seven_day: None,
        }));
    }
    events.push(AgentEvent::TurnDone {
        is_error,
        text,
        cost_usd: 0.0,
    });
    events
}

fn rate_limits(limits: &Value) -> Vec<AgentEvent> {
    let primary = limits.get("primary").filter(|v| !v.is_null());
    let secondary = limits.get("secondary").filter(|v| !v.is_null());
    let percent = |window: Option<&Value>| {
        window
            .and_then(|w| w["usedPercent"].as_f64())
            .map(|p| (p / 100.0).clamp(0.0, 1.0))
    };
    let five_hour = percent(primary);
    let seven_day = percent(secondary);
    let primary_reset = primary.and_then(|w| w["resetsAt"].as_u64()).unwrap_or(0);
    let secondary_reset = secondary.and_then(|w| w["resetsAt"].as_u64()).unwrap_or(0);
    let reached = !limits["rateLimitReachedType"].is_null()
        || five_hour.is_some_and(|v| v >= 1.0)
        || seven_day.is_some_and(|v| v >= 1.0);
    let warning = five_hour.is_some_and(|v| v >= 0.8) || seven_day.is_some_and(|v| v >= 0.8);
    let status = if reached {
        LimitStatus::Rejected
    } else if warning {
        LimitStatus::Warning
    } else {
        LimitStatus::Allowed
    };
    let resets_at = if seven_day.is_some_and(|v| v >= 1.0) && secondary_reset > 0 {
        secondary_reset
    } else if primary_reset > 0 {
        primary_reset
    } else {
        secondary_reset
    };
    vec![AgentEvent::Usage(Usage {
        status,
        resets_at,
        five_hour,
        seven_day,
    })]
}

fn first_changed_path(item: &Value) -> Option<String> {
    item["changes"]
        .as_array()?
        .first()?
        .get("path")?
        .as_str()
        .map(str::to_string)
}

fn changed_paths(item: &Value) -> Vec<String> {
    item["changes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|change| change["path"].as_str().map(str::to_string))
        .collect()
}

fn content_items_text(items: &Value) -> String {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn rpc_id_string(rpc_id: &Value) -> String {
    match rpc_id {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::tools::ASK_USER_TOOL;

    #[test]
    fn default_model_prefers_non_hidden_default_from_model_list() {
        let result = json!({
            "data": [
                { "id": "old-hidden", "isDefault": true, "hidden": true },
                { "id": "gpt-6.0", "isDefault": false, "hidden": false },
                { "id": "gpt-6.1-sol", "isDefault": true, "hidden": false }
            ]
        });
        assert_eq!(
            default_model_from_list(&result).as_deref(),
            Some("gpt-6.1-sol")
        );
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
        let AgentEvent::Permission(request) = event else {
            panic!("expected Permission, got {event:?}");
        };
        assert_eq!(request.request_id, "call_1");
        assert_eq!(request.tool_name, ASK_USER_TOOL);
        assert_eq!(request.input["question"], "Which split?");
        assert_eq!(target.rpc_id, json!(42));
        assert_eq!(
            target.kind,
            PendingKind::DynamicTool {
                tool_name: "ask_user".to_string()
            }
        );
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
        let events = parse_notification("account/rateLimits/updated", &params);
        let [AgentEvent::Usage(usage)] = events.as_slice() else {
            panic!("expected Usage, got {events:?}");
        };
        assert_eq!(usage.status, LimitStatus::Rejected);
        assert_eq!(usage.five_hour, Some(0.6));
        assert_eq!(usage.seven_day, Some(1.0));
        assert_eq!(usage.resets_at, 1_796_000_000);
    }

    #[test]
    fn item_notifications_translate_commands_messages_and_mcp_tools() {
        let started = parse_notification(
            "item/started",
            &json!({ "item": { "type": "commandExecution", "id": "c1", "command": "pytest -q" } }),
        );
        assert!(matches!(
            started.as_slice(),
            [AgentEvent::ToolUse { name, input, .. }] if name == "Bash" && input["command"] == "pytest -q"
        ));

        let completed = parse_notification(
            "item/completed",
            &json!({
                "item": {
                    "type": "commandExecution",
                    "id": "c1",
                    "aggregatedOutput": "3 passed",
                    "exitCode": 0,
                    "status": "completed"
                }
            }),
        );
        assert!(matches!(
            completed.as_slice(),
            [AgentEvent::ToolResult { tool_use_id, text, is_error: false, .. }]
                if tool_use_id == "c1" && text == "3 passed"
        ));

        let msg = parse_notification(
            "item/completed",
            &json!({ "item": { "type": "agentMessage", "id": "m1", "text": "Done." } }),
        );
        assert!(matches!(
            msg.as_slice(),
            [AgentEvent::Text { uuid, text }] if uuid == "m1" && text == "Done."
        ));

        let mcp = parse_notification(
            "item/started",
            &json!({
                "item": {
                    "type": "mcpToolCall",
                    "id": "t1",
                    "server": "rlab",
                    "tool": "complete_step",
                    "arguments": { "step": "impl" }
                }
            }),
        );
        assert!(matches!(
            mcp.as_slice(),
            [AgentEvent::ToolUse { name, .. }] if name == "mcp__rlab__complete_step"
        ));
    }

    #[test]
    fn failed_usage_limit_turn_marks_rejected_and_error() {
        let events = parse_notification(
            "turn/completed",
            &json!({
                "threadId": "thr_1",
                "turn": {
                    "id": "t1",
                    "status": "failed",
                    "error": {
                        "message": "Usage limit exceeded",
                        "codexErrorInfo": "usageLimitExceeded"
                    }
                }
            }),
        );
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::Usage(usage) if usage.status == LimitStatus::Rejected
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::TurnDone { is_error: true, text, .. } if text.contains("Usage limit")
        )));
    }
}
