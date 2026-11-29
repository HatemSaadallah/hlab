//! Translating AGY's tool calls into the studio's common tool names and events.
//!
//! `agy` 1.5 sends, on every `tool_call`, `tool_call_update` and permission request,
//! the ACP fields `toolCallId`, `title` ("Run <tool>"), `kind` and `rawInput`, plus a
//! non-standard `name` holding the tool's own name (`mcp_rlab_complete_step`,
//! `run_command`, ...). Assay keys on `name` and falls back to the title.

use serde_json::{Value, json};

use super::protocol::RLAB_SERVER;
use crate::agent::protocol::{AgentEvent, PermissionRequest};
use crate::agent::tools::prefixed_name;

/// ACP permission option kinds Assay answers with. `allow_always` / `reject_always`
/// would change the agent's saved rules, so they are never chosen.
const ALLOW_ONCE: &str = "allow_once";
const REJECT_ONCE: &str = "reject_once";

/// The tool's own name in an AGY tool call.
pub fn tool_name(tool_call: &Value) -> &str {
    if let Some(name) = tool_call["name"].as_str().filter(|s| !s.is_empty()) {
        return name;
    }
    let title = tool_call["title"].as_str().unwrap_or_default();
    title.strip_prefix("Run ").unwrap_or(title)
}

/// The bare Assay tool name, when `raw_name` is one of Assay's own MCP tools.
pub fn rlab_tool(raw_name: &str) -> Option<&str> {
    raw_name
        .strip_prefix("mcp_")?
        .strip_prefix(RLAB_SERVER)?
        .strip_prefix('_')
}

fn raw_input(tool_call: &Value) -> &Value {
    tool_call
        .get("rawInput")
        .filter(|v| !v.is_null())
        .unwrap_or(&tool_call["args"])
}

/// Normalize AGY tool names and inputs to the common names `rlab-app` summarizes cleanly.
pub fn normalize_tool(raw_name: &str, raw_input: &Value) -> (String, Value) {
    if let Some(bare) = rlab_tool(raw_name) {
        return (prefixed_name(bare), raw_input.clone());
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
        "write_to_file"
            | "write_file"
            | "replace_file_content"
            | "multi_replace_file_content"
            | "edit_file"
    ) {
        return None;
    }
    ["Path", "TargetFile", "file_path"]
        .iter()
        .find_map(|k| raw_input[*k].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// A `session/request_permission` request, read into what the studio needs.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionAsk {
    pub raw_name: String,
    pub request: PermissionRequest,
    pub allow_once: Option<String>,
    pub reject_once: Option<String>,
}

/// Read a permission request. `request_id` is the key the studio answers with.
pub fn parse_permission_request(request_id: String, params: &Value) -> PermissionAsk {
    let tool_call = &params["toolCall"];
    let raw_name = tool_name(tool_call).to_string();
    let (tool_name, input) = normalize_tool(&raw_name, raw_input(tool_call));
    let display_name = tool_call["title"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&tool_name)
        .to_string();
    let option = |kind: &str| {
        params["options"].as_array().and_then(|list| {
            list.iter()
                .find(|opt| opt["kind"].as_str() == Some(kind))
                .and_then(|opt| opt["optionId"].as_str())
                .map(str::to_string)
        })
    };
    PermissionAsk {
        raw_name,
        request: PermissionRequest {
            request_id,
            tool_name,
            display_name,
            input,
        },
        allow_once: option(ALLOW_ONCE),
        reject_once: option(REJECT_ONCE),
    }
}

/// Convert a `session/update` tool call notification into an [`AgentEvent`], if ready.
pub fn parse_tool_update(update: &Value) -> Option<AgentEvent> {
    let kind = update["sessionUpdate"].as_str()?;
    let id = update["toolCallId"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let raw_name = tool_name(update);
    let raw_input = raw_input(update);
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
            Some(AgentEvent::ToolResult {
                tool_use_id: id,
                text: tool_result_text(update),
                is_error: status == "failed",
                file_path: edited_file_path(raw_name, raw_input),
            })
        }
        _ => None,
    }
}

fn tool_result_text(update: &Value) -> String {
    let Some(items) = update["content"].as_array() else {
        return String::new();
    };
    items
        .iter()
        .filter_map(|item| {
            item["content"]["text"]
                .as_str()
                .or_else(|| item["text"].as_str())
        })
        .collect::<Vec<_>>()
        .join("\n")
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
    fn tool_name_falls_back_to_the_title() {
        let call = json!({ "title": "Run mcp_rlab_report_blocked", "kind": "other" });
        assert_eq!(tool_name(&call), "mcp_rlab_report_blocked");
        assert_eq!(rlab_tool(tool_name(&call)), Some("report_blocked"));
        assert_eq!(rlab_tool("mcp_rlabs_x"), None);
    }

    /// The exact shape `agy` 1.5.18 sends for an MCP tool in `default` mode.
    #[test]
    fn real_agy_permission_request_picks_allow_once_and_reject_once() {
        let params = json!({
            "sessionId": "s",
            "toolCall": {
                "sessionUpdate": "tool_call",
                "toolCallId": "call_1",
                "name": "mcp_rlab_complete_step",
                "args": { "step": "work", "toolSummary": "Complete work step" },
                "status": "pending",
                "kind": "other",
                "title": "Run mcp_rlab_complete_step",
                "rawInput": { "step": "work", "toolSummary": "Complete work step" }
            },
            "options": [
                { "optionId": "always", "name": "Always", "kind": "allow_always" },
                { "optionId": "allow", "name": "Allow", "kind": "allow_once" },
                { "optionId": "deny", "name": "Deny", "kind": "reject_once" }
            ]
        });
        let ask = parse_permission_request("perm:1".into(), &params);
        assert_eq!(ask.allow_once.as_deref(), Some("allow"));
        assert_eq!(ask.reject_once.as_deref(), Some("deny"));
        assert_eq!(ask.request.tool_name, "mcp__rlab__complete_step");
        assert_eq!(ask.request.input["step"], "work");
    }

    #[test]
    fn missing_once_options_are_not_invented() {
        let params = json!({
            "toolCall": { "name": "run_command", "rawInput": {} },
            "options": [{ "optionId": "always", "kind": "allow_always" }]
        });
        let ask = parse_permission_request("perm:2".into(), &params);
        assert_eq!(ask.allow_once, None);
        assert_eq!(ask.reject_once, None);
    }
}
