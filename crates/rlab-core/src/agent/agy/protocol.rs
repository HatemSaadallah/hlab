//! ACP (Agent Client Protocol) JSON-RPC 2.0 builders and event translators for `agy acp`.

use serde_json::{Value, json};

use crate::agent::protocol::{AgentEvent, PermissionRequest};
use crate::agent::session::SessionConfig;
use crate::types::PermissionMode;

#[derive(Debug, Clone, PartialEq)]
pub struct PendingPermission {
    pub rpc_id: Value,
    pub allow_option_id: String,
    pub reject_option_id: String,
}

const AUTO_ALLOWED_RLAB_TOOLS: [&str; 7] = [
    "mcp_rlab_complete_step",
    "mcp_rlab_report_blocked",
    "mcp_rlab_propose_flow",
    "mcp_rlab_record_decision",
    "mcp_rlab_workflow_status",
    "mcp_rlab_substep_details",
    "mcp_rlab_commit_and_push",
];

pub fn initialize_request(id: u64) -> String {
    rpc_request(
        id,
        "initialize",
        json!({
            "protocolVersion": 1,
            "clientCapabilities": {}
        }),
    )
}

pub fn session_new_request(id: u64, config: &SessionConfig) -> String {
    rpc_request(
        id,
        "session/new",
        json!({
            "cwd": config.project,
            "mcpServers": mcp_servers_for(config),
            "_meta": {
                "antigravity": {
                    "systemPrompt": {
                        "append": agy_instructions(&config.system_prompt)
                    }
                }
            }
        }),
    )
}

pub fn session_resume_request(id: u64, session_id: &str, config: &SessionConfig) -> String {
    rpc_request(
        id,
        "session/resume",
        json!({
            "sessionId": session_id,
            "cwd": config.project,
            "mcpServers": mcp_servers_for(config),
            "_meta": {
                "antigravity": {
                    "systemPrompt": {
                        "append": agy_instructions(&config.system_prompt)
                    }
                }
            }
        }),
    )
}

pub fn mode_id(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::AcceptEdits => Some("accept-edits"),
        PermissionMode::Ask => Some("default"),
        PermissionMode::Plan => Some("plan"),
        PermissionMode::BypassPermissions => None,
    }
}

pub fn session_set_mode_request(id: u64, session_id: &str, mode: &str) -> String {
    rpc_request(
        id,
        "session/set_mode",
        json!({ "sessionId": session_id, "modeId": mode }),
    )
}

pub fn session_set_model_request(id: u64, session_id: &str, model_id: &str) -> String {
    rpc_request(
        id,
        "session/set_model",
        json!({ "sessionId": session_id, "modelId": model_id }),
    )
}

pub fn session_prompt_request(id: u64, session_id: &str, text: &str) -> String {
    rpc_request(
        id,
        "session/prompt",
        json!({
            "sessionId": session_id,
            "prompt": [{ "type": "text", "text": text }]
        }),
    )
}

pub fn session_cancel_notification(session_id: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "method": "session/cancel",
        "params": { "sessionId": session_id }
    })
    .to_string()
}

pub fn permission_response(rpc_id: &Value, option_id: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "result": {
            "outcome": {
                "outcome": "selected",
                "optionId": option_id
            }
        }
    })
    .to_string()
}

pub fn is_auto_allowed_rlab_tool(name: &str) -> bool {
    AUTO_ALLOWED_RLAB_TOOLS.contains(&name)
}

/// Normalize AGY tool names and inputs to the common names `rlab-app` summarizes cleanly.
pub fn normalize_tool(raw_name: &str, raw_input: &Value) -> (String, Value) {
    if let Some(rest) = raw_name.strip_prefix("mcp_rlab_") {
        return (format!("mcp__rlab__{rest}"), raw_input.clone());
    }
    let field = |keys: &[&str]| -> String {
        keys.iter()
            .find_map(|k| raw_input[*k].as_str())
            .unwrap_or_default()
            .to_string()
    };
    match raw_name {
        "run_command" => (
            "Bash".to_string(),
            json!({ "command": field(&["CommandLine", "command"]) }),
        ),
        "view_file" | "read_file" => (
            "Read".to_string(),
            json!({ "file_path": field(&["Path", "AbsolutePath", "file_path"]) }),
        ),
        "write_to_file" | "write_file" => (
            "Write".to_string(),
            json!({ "file_path": field(&["Path", "TargetFile", "file_path"]) }),
        ),
        "replace_file_content" | "multi_replace_file_content" | "edit_file" => (
            "Edit".to_string(),
            json!({ "file_path": field(&["Path", "TargetFile", "file_path"]) }),
        ),
        "grep_search" | "find_by_name" => (
            "Grep".to_string(),
            json!({ "pattern": field(&["Query", "Pattern", "pattern"]) }),
        ),
        "search_web" => (
            "WebSearch".to_string(),
            json!({ "query": field(&["query", "Query"]) }),
        ),
        other => (other.to_string(), raw_input.clone()),
    }
}

/// Extract a written/edited file path from a completed AGY tool call, if applicable.
pub fn edited_file_path(raw_name: &str, raw_input: &Value) -> Option<String> {
    if !matches!(
        raw_name,
        "write_to_file" | "write_file" | "replace_file_content" | "multi_replace_file_content" | "edit_file"
    ) {
        return None;
    }
    ["Path", "TargetFile", "file_path"]
        .iter()
        .find_map(|k| raw_input[*k].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn parse_permission_request(
    rpc_id: Value,
    params: &Value,
) -> (Option<String>, PermissionRequest, PendingPermission) {
    let tool_call = &params["toolCall"];
    let raw_name = tool_call["name"].as_str().unwrap_or_default();
    let raw_input = tool_call
        .get("rawInput")
        .filter(|v| !v.is_null())
        .unwrap_or(&tool_call["args"]);
    let (tool_name, input) = normalize_tool(raw_name, raw_input);
    let display_name = tool_call["title"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&tool_name)
        .to_string();
    let request_id = tool_call["toolCallId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map_or_else(|| rpc_id.to_string(), str::to_string);

    let options = params["options"].as_array();
    let find_opt = |needle: &str| {
        options.and_then(|list| {
            list.iter().find_map(|opt| {
                let kind = opt["kind"].as_str().unwrap_or_default();
                kind.contains(needle)
                    .then(|| opt["optionId"].as_str().map(str::to_string))
                    .flatten()
            })
        })
    };
    let allow_option_id = find_opt("allow").unwrap_or_else(|| "allow".to_string());
    let reject_option_id = find_opt("reject").unwrap_or_else(|| "reject".to_string());
    let auto_allow = is_auto_allowed_rlab_tool(raw_name).then(|| allow_option_id.clone());
    let request = PermissionRequest {
        request_id,
        tool_name,
        display_name,
        input,
    };
    let pending = PendingPermission {
        rpc_id,
        allow_option_id,
        reject_option_id,
    };
    (auto_allow, request, pending)
}

/// Convert a `session/update` tool call notification into an [`AgentEvent`], if ready.
pub fn parse_tool_update(update: &Value) -> Option<AgentEvent> {
    let kind = update["sessionUpdate"].as_str()?;
    let id = update["toolCallId"].as_str().unwrap_or_default().to_string();
    let raw_name = update["name"].as_str().unwrap_or_default();
    let raw_input = update
        .get("rawInput")
        .filter(|v| !v.is_null())
        .unwrap_or(&update["args"]);
    match kind {
        "tool_call" => {
            let (name, input) = normalize_tool(raw_name, raw_input);
            Some(AgentEvent::ToolUse {
                uuid: id.clone(),
                id,
                name,
                input,
                parent: None,
            })
        }
        "tool_call_update" => {
            let status = update["status"].as_str().unwrap_or_default();
            if status != "completed" && status != "failed" {
                return None;
            }
            let text = update["content"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| {
                            item["content"]["text"]
                                .as_str()
                                .or_else(|| item["text"].as_str())
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            Some(AgentEvent::ToolResult {
                tool_use_id: id,
                text,
                is_error: status == "failed",
                file_path: edited_file_path(raw_name, raw_input),
            })
        }
        _ => None,
    }
}

fn mcp_servers_for(config: &SessionConfig) -> Value {
    let mut servers = vec![json!({
        "name": "rlab",
        "command": config.rlab,
        "args": ["mcp"],
        "env": [
            { "name": "RLAB_PROJECT", "value": config.project },
            { "name": "RLAB_CARD", "value": config.card_id },
            { "name": "RLAB_HOST", "value": "agy" }
        ]
    })];
    for (name, spec) in &config.mcp_servers {
        if name == "rlab" {
            continue;
        }
        let Some(command) = spec["command"].as_str() else {
            continue;
        };
        let args: Vec<Value> = spec["args"].as_array().cloned().unwrap_or_default();
        let env: Vec<Value> = spec["env"]
            .as_object()
            .map(|map| {
                map.iter()
                    .filter_map(|(k, v)| {
                        v.as_str()
                            .map(|val| json!({ "name": k, "value": val }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        servers.push(json!({
            "name": name,
            "command": command,
            "args": args,
            "env": env
        }));
    }
    Value::Array(servers)
}

fn agy_instructions(system_prompt: &str) -> String {
    format!(
        "{system_prompt}\n\n## Tool names in Antigravity (AGY)\n\
         Where instructions above name `mcp__rlab__<tool>`, call `mcp_rlab_<tool>` from the \
         `rlab` MCP server. To ask the researcher a question, use your built-in `ask_question` \
         tool or ask concisely in your reply and wait."
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_rlab_mcp_and_native_agy_tools() {
        let (name, _) = normalize_tool("mcp_rlab_complete_step", &json!({ "step": "work" }));
        assert_eq!(name, "mcp__rlab__complete_step");

        let (name, input) = normalize_tool("run_command", &json!({ "CommandLine": "pytest -q" }));
        assert_eq!(name, "Bash");
        assert_eq!(input["command"], "pytest -q");

        let (name, input) = normalize_tool("write_to_file", &json!({ "Path": "/p/a.py" }));
        assert_eq!(name, "Write");
        assert_eq!(input["file_path"], "/p/a.py");
    }

    #[test]
    fn rlab_workflow_tools_are_auto_allowed_in_permission_requests() {
        let params = json!({
            "toolCall": {
                "toolCallId": "c1",
                "name": "mcp_rlab_complete_step",
                "title": "Run mcp_rlab_complete_step",
                "rawInput": { "step": "work" }
            },
            "options": [
                { "optionId": "allow_1", "kind": "allow_once" },
                { "optionId": "reject_1", "kind": "reject_once" }
            ]
        });
        let (auto, req, pending) = parse_permission_request(json!(7), &params);
        assert_eq!(auto.as_deref(), Some("allow_1"));
        assert_eq!(req.tool_name, "mcp__rlab__complete_step");
        assert_eq!(pending.reject_option_id, "reject_1");
    }
}
