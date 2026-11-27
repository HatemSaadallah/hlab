//! Codex thread items (`item/started`, `item/completed`) as studio tool and text events.

use serde_json::{Value, json};

use super::text_field;
use crate::agent::protocol::AgentEvent;
use crate::agent::tools::prefixed_name;

/// A started item becomes a tool call; messages and other items show on completion.
pub(super) fn item_started(item: &Value) -> Vec<AgentEvent> {
    let id = text_field(&item["id"]);
    let (name, input) = match item["type"].as_str().unwrap_or_default() {
        "commandExecution" => (
            "Bash".to_string(),
            json!({ "command": text_field(&item["command"]) }),
        ),
        "fileChange" => {
            let path = changed_paths(item).into_iter().next().unwrap_or_default();
            ("Edit".to_string(), json!({ "file_path": path }))
        }
        "mcpToolCall" => (mcp_tool_name(item), item["arguments"].clone()),
        "dynamicToolCall" => (
            prefixed_name(&text_field(&item["tool"])),
            item["arguments"].clone(),
        ),
        "webSearch" => (
            "WebSearch".to_string(),
            json!({ "query": text_field(&item["query"]) }),
        ),
        _ => return Vec::new(),
    };
    vec![AgentEvent::ToolUse {
        uuid: id.clone(),
        id,
        name,
        input,
        parent: None,
    }]
}

pub(super) fn item_completed(item: &Value) -> Vec<AgentEvent> {
    let id = text_field(&item["id"]);
    match item["type"].as_str().unwrap_or_default() {
        "agentMessage" => agent_message(id, item),
        "commandExecution" => {
            let failed = status_is(item, &["failed"])
                || item["exitCode"].as_i64().is_some_and(|code| code != 0);
            vec![tool_result(
                id,
                text_field(&item["aggregatedOutput"]),
                failed,
            )]
        }
        "fileChange" => file_change_results(id, item),
        "mcpToolCall" => {
            let error = item["error"]["message"].as_str().map(str::to_string);
            let is_error = status_is(item, &["failed"]) || error.is_some();
            let text = error.unwrap_or_else(|| content_items_text(&item["result"]["content"]));
            vec![tool_result(id, text, is_error)]
        }
        "dynamicToolCall" => {
            let is_error = status_is(item, &["failed"]) || item["success"].as_bool() == Some(false);
            vec![tool_result(
                id,
                content_items_text(&item["contentItems"]),
                is_error,
            )]
        }
        "webSearch" => vec![tool_result(id, text_field(&item["query"]), false)],
        _ => Vec::new(),
    }
}

fn agent_message(id: String, item: &Value) -> Vec<AgentEvent> {
    let text = text_field(&item["text"]);
    if text.is_empty() {
        return Vec::new();
    }
    vec![AgentEvent::Text { uuid: id, text }]
}

/// One result per changed file, so the studio can show each edited path.
fn file_change_results(id: String, item: &Value) -> Vec<AgentEvent> {
    let failed = status_is(item, &["failed", "declined"]);
    let paths = changed_paths(item);
    if paths.is_empty() {
        return vec![tool_result(id, String::new(), failed)];
    }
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

fn tool_result(tool_use_id: String, text: String, is_error: bool) -> AgentEvent {
    AgentEvent::ToolResult {
        tool_use_id,
        text,
        is_error,
        file_path: None,
    }
}

fn mcp_tool_name(item: &Value) -> String {
    let server = text_field(&item["server"]);
    let tool = text_field(&item["tool"]);
    if server.is_empty() {
        tool
    } else {
        format!("mcp__{server}__{tool}")
    }
}

fn status_is(item: &Value, statuses: &[&str]) -> bool {
    item["status"]
        .as_str()
        .is_some_and(|status| statuses.contains(&status))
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
