//! ACP (Agent Client Protocol) JSON-RPC 2.0 messages Assay writes to `agy acp`.

use std::path::Path;

use serde_json::{Value, json};

use super::bridge::STUDIO_SOCKET_ENV;
use crate::agent::session::SessionConfig;
use crate::types::{AgentBackend, PermissionMode};

/// JSON-RPC "method not found", for agent requests Assay does not implement.
pub const METHOD_NOT_FOUND: i64 = -32601;
/// ACP "resource not found": `agy` answers `session/load` of an unknown id with it.
pub const RESOURCE_NOT_FOUND: i64 = -32002;

/// The MCP server name Assay's own tools live under. AGY exposes them as
/// `mcp_rlab_<tool>`, so no other server may use this name or prefix.
pub const RLAB_SERVER: &str = "rlab";

/// How a saved conversation is reopened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMethod {
    New,
    /// Restore without replaying history.
    Resume,
    /// Restore by replaying history; Assay drops the replayed updates.
    Load,
}

impl OpenMethod {
    fn name(self) -> &'static str {
        match self {
            OpenMethod::New => "session/new",
            OpenMethod::Resume => "session/resume",
            OpenMethod::Load => "session/load",
        }
    }
}

/// `initialize`. Assay advertises form elicitation so AGY's own `ask_question` tool
/// reaches the studio as an `elicitation/create` request.
pub fn initialize_request(id: u64) -> String {
    rpc_request(
        id,
        "initialize",
        json!({
            "protocolVersion": 1,
            "clientCapabilities": { "elicitation": { "form": {} } }
        }),
    )
}

/// `session/new`, `session/resume` or `session/load` (the last two with `session_id`).
pub fn session_open_request(
    id: u64,
    method: OpenMethod,
    session_id: Option<&str>,
    config: &SessionConfig,
    studio_socket: Option<&Path>,
) -> String {
    let mut params = json!({
        "cwd": config.project,
        "mcpServers": mcp_servers_for(config, studio_socket),
        "_meta": {
            "antigravity": {
                "systemPrompt": {
                    "append": agy_instructions(&config.system_prompt, studio_socket.is_some())
                }
            }
        }
    });
    if let Some(sid) = session_id {
        params["sessionId"] = json!(sid);
    }
    // AGY finds the role's skills in `<dir>/.agents/skills` of an extra workspace folder;
    // it is passed on every open, as a resumed session does not keep it.
    if let Some(dir) = config.skills.dir.as_ref() {
        params["additionalDirectories"] = json!([dir]);
    }
    rpc_request(id, method.name(), params)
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

/// Answer a permission request with one of its options. ACP outcomes carry no free
/// text, so a reason travels in `_meta`, where an agent may or may not show it.
pub fn permission_selected(rpc_id: &Value, option_id: &str, reason: Option<&str>) -> String {
    let mut outcome = json!({ "outcome": "selected", "optionId": option_id });
    if let Some(reason) = reason {
        outcome["_meta"] = json!({ "rlab": { "message": reason } });
    }
    rpc_result(rpc_id, json!({ "outcome": outcome }))
}

/// Answer a permission request as cancelled, as ACP requires after `session/cancel`.
pub fn permission_cancelled(rpc_id: &Value) -> String {
    rpc_result(rpc_id, json!({ "outcome": { "outcome": "cancelled" } }))
}

/// Answer an `elicitation/create` form: `accept` with `content`, `decline` or `cancel`.
pub fn elicitation_reply(rpc_id: &Value, action: &str, content: Option<Value>) -> String {
    let mut result = json!({ "action": action });
    if let Some(content) = content {
        result["content"] = content;
    }
    rpc_result(rpc_id, result)
}

pub fn error_reply(rpc_id: &Value, code: i64, message: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "error": { "code": code, "message": message }
    })
    .to_string()
}

/// Whether a user-configured MCP server would be mistaken for Assay's own tools.
pub fn clashes_with_rlab(server_name: &str) -> bool {
    server_name == RLAB_SERVER || server_name.starts_with(&format!("{RLAB_SERVER}_"))
}

fn mcp_servers_for(config: &SessionConfig, studio_socket: Option<&Path>) -> Value {
    let mut env = vec![
        json!({ "name": "RLAB_PROJECT", "value": config.project }),
        json!({ "name": "RLAB_CARD", "value": config.card_id }),
        json!({ "name": "RLAB_HOST", "value": AgentBackend::Agy.as_str() }),
    ];
    if let Some(socket) = studio_socket {
        env.push(json!({ "name": STUDIO_SOCKET_ENV, "value": socket }));
    }
    let mut servers = vec![json!({
        "name": RLAB_SERVER,
        "command": config.rlab,
        "args": ["mcp"],
        "env": env
    })];
    for (name, spec) in &config.mcp_servers {
        if clashes_with_rlab(name) {
            continue;
        }
        if let Some(server) = user_server(name, spec) {
            servers.push(server);
        }
    }
    Value::Array(servers)
}

/// A stdio MCP server from the project's settings, in ACP's shape. Servers without a
/// `command` (URL servers) are not supported by ACP stdio and are left out.
fn user_server(name: &str, spec: &Value) -> Option<Value> {
    let command = spec["command"].as_str()?;
    let args: Vec<Value> = spec["args"].as_array().cloned().unwrap_or_default();
    let env: Vec<Value> = spec["env"]
        .as_object()
        .map(|map| {
            map.iter()
                .filter_map(|(k, v)| v.as_str().map(|val| json!({ "name": k, "value": val })))
                .collect()
        })
        .unwrap_or_default();
    Some(json!({ "name": name, "command": command, "args": args, "env": env }))
}

fn agy_instructions(system_prompt: &str, studio_bridge: bool) -> String {
    let questions = if studio_bridge {
        "To ask the researcher a question, call `mcp_rlab_ask_user` and wait for its \
         answer; your built-in `ask_question` tool also reaches them."
    } else {
        "`mcp_rlab_ask_user` and the lead's substep tools are not available in this \
         session. To ask the researcher a question, use your built-in `ask_question` tool."
    };
    format!(
        "{system_prompt}\n\n## Tool names in Antigravity (AGY)\n\
         Where instructions above name `mcp__rlab__<tool>`, call `mcp_rlab_<tool>` from the \
         `rlab` MCP server. {questions}"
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

fn rpc_result(rpc_id: &Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": rpc_id, "result": result }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rlab_prefixed_servers_clash_with_rlab_tools() {
        assert!(clashes_with_rlab("rlab"));
        assert!(clashes_with_rlab("rlab_extra"));
        assert!(!clashes_with_rlab("rlabs"));
        assert!(!clashes_with_rlab("github"));
    }

    #[test]
    fn reject_reason_travels_in_meta() {
        let line = permission_selected(&json!("3"), "deny", Some("Not now."));
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], "3");
        assert_eq!(reply["result"]["outcome"]["optionId"], "deny");
        assert_eq!(
            reply["result"]["outcome"]["_meta"]["rlab"]["message"],
            "Not now."
        );
    }

    #[test]
    fn the_roles_skill_folder_is_an_extra_workspace_folder_on_every_open() {
        let mut config = crate::agent::codex::test_config();
        let without: Value = serde_json::from_str(&session_open_request(
            1,
            OpenMethod::New,
            None,
            &config,
            None,
        ))
        .unwrap();
        assert!(without["params"].get("additionalDirectories").is_none());

        config.skills.dir = Some("/proj/.rlab/state/skills/lead".into());
        for method in [OpenMethod::New, OpenMethod::Resume, OpenMethod::Load] {
            let line = session_open_request(2, method, Some("s1"), &config, None);
            let request: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(
                request["params"]["additionalDirectories"],
                json!(["/proj/.rlab/state/skills/lead"])
            );
        }
    }
}
