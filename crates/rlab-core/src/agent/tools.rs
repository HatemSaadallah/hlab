//! Shared tool definitions for studio-handled tools (`ask_user` and the lead's
//! agent-control tools). Both the CLI's MCP server (for Claude Code) and Codex's
//! `dynamicTools` use these definitions so the two backends expose the same interface.

use serde_json::{Value, json};

/// Bare tool names (used by `rlab mcp` and Codex `dynamicTools`).
pub const ASK_TOOL: &str = "ask_user";
pub const MESSAGE_TOOL: &str = "message_substep";
pub const START_TOOL: &str = "start_substep";
pub const STOP_TOOL: &str = "stop_substep";

/// Prefixed names as Claude Code exposes them and as `rlab-app` routes them.
pub const ASK_USER_TOOL: &str = "mcp__rlab__ask_user";
pub const STUDIO_TOOLS: [&str; 3] = [
    "mcp__rlab__message_substep",
    "mcp__rlab__start_substep",
    "mcp__rlab__stop_substep",
];

const ASK_DESCRIPTION: &str = "Ask the researcher a question and wait for the answer. Use it \
for every decision that belongs to them: base model, dataset and licence, compute budget, \
primary metric, anything costly or remote, and whenever the request is ambiguous. Offer 2-4 \
concrete options when you can. Leave `answer` empty: the studio fills it in.";

const CODEX_ASK_DESCRIPTION: &str = "Ask the researcher a question and wait for the answer. Use it \
for every decision that belongs to them: base model, dataset and licence, compute budget, \
primary metric, anything costly or remote, and whenever the request is ambiguous. Offer 2-4 \
concrete options when you can.";

/// Normalize a bare rlab tool name to the `mcp__rlab__` form used across the studio.
pub fn prefixed_name(bare_name: &str) -> String {
    if bare_name.starts_with("mcp__") {
        bare_name.to_string()
    } else {
        format!("mcp__rlab__{bare_name}")
    }
}

/// MCP definition for `ask_user` (includes the studio-filled `answer` parameter).
pub fn ask_tool_definition() -> Value {
    json!({
        "name": ASK_TOOL,
        "description": ASK_DESCRIPTION,
        "inputSchema": ask_schema(true),
    })
}

/// MCP definitions for the lead's studio-handled tools (include studio-filled `result`).
pub fn studio_lead_tool_definitions() -> Vec<Value> {
    lead_tools(true)
        .into_iter()
        .map(|(name, description, schema)| {
            json!({
                "name": name,
                "description": description,
                "inputSchema": schema,
            })
        })
        .collect()
}

/// Codex `dynamicTools` specs for `thread/start`. Workers get `ask_user`; the project
/// lead also gets `message_substep`, `start_substep` and `stop_substep`.
pub fn codex_dynamic_tools(is_lead: bool) -> Vec<Value> {
    let mut tools = vec![json!({
        "type": "function",
        "name": ASK_TOOL,
        "description": CODEX_ASK_DESCRIPTION,
        "inputSchema": ask_schema(false),
    })];
    if is_lead {
        for (name, description, schema) in lead_tools(false) {
            tools.push(json!({
                "type": "function",
                "name": name,
                "description": description,
                "inputSchema": schema,
            }));
        }
    }
    tools
}

fn ask_schema(include_answer_field: bool) -> Value {
    let mut properties = serde_json::Map::new();
    properties.insert(
        "question".to_string(),
        json!({ "type": "string", "description": "The question, ending with a question mark." }),
    );
    properties.insert(
        "header".to_string(),
        json!({ "type": "string", "description": "A 1-3 word label, e.g. 'Base model'." }),
    );
    properties.insert(
        "options".to_string(),
        json!({
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "label": { "type": "string" },
                    "description": { "type": "string" }
                },
                "required": ["label"]
            }
        }),
    );
    if include_answer_field {
        properties.insert(
            "answer".to_string(),
            json!({ "type": "string", "description": "Filled in by the studio. Leave empty." }),
        );
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": ["question"]
    })
}

fn lead_tools(include_result_field: bool) -> Vec<(&'static str, &'static str, Value)> {
    let substep = json!({ "type": "string", "description": "The substep id (or its task id)." });
    let result =
        json!({ "type": "string", "description": "Filled in by the studio. Leave empty." });

    let mut message_props = serde_json::Map::new();
    message_props.insert("substep".to_string(), substep.clone());
    message_props.insert("message".to_string(), json!({ "type": "string" }));
    if include_result_field {
        message_props.insert("result".to_string(), result.clone());
    }

    let mut target_props = serde_json::Map::new();
    target_props.insert("substep".to_string(), substep);
    if include_result_field {
        target_props.insert("result".to_string(), result);
    }

    vec![
        (
            MESSAGE_TOOL,
            "Send a substep's agent an instruction from the researcher or from you. Starts the agent if it is not running.",
            json!({
                "type": "object",
                "properties": message_props,
                "required": ["substep", "message"]
            }),
        ),
        (
            START_TOOL,
            "Start a substep's agent (if its prerequisites have passed).",
            json!({
                "type": "object",
                "properties": target_props.clone(),
                "required": ["substep"]
            }),
        ),
        (
            STOP_TOOL,
            "Stop a substep's agent. Its conversation is kept and can be resumed.",
            json!({
                "type": "object",
                "properties": target_props,
                "required": ["substep"]
            }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_dynamic_tools_give_workers_ask_user_and_lead_studio_controls() {
        let worker = codex_dynamic_tools(false);
        assert_eq!(worker.len(), 1);
        assert_eq!(worker[0]["type"], "function");
        assert_eq!(worker[0]["name"], ASK_TOOL);
        assert!(worker[0]["inputSchema"]["properties"].get("answer").is_none());

        let lead = codex_dynamic_tools(true);
        let names: Vec<&str> = lead
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec![ASK_TOOL, MESSAGE_TOOL, START_TOOL, STOP_TOOL]);
        assert!(lead[1]["inputSchema"]["properties"].get("result").is_none());
    }

    #[test]
    fn prefixed_name_normalizes_bare_names_once() {
        assert_eq!(prefixed_name("ask_user"), ASK_USER_TOOL);
        assert_eq!(prefixed_name(ASK_USER_TOOL), ASK_USER_TOOL);
    }
}
