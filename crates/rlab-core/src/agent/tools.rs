//! Shared tool definitions for studio-handled tools (`ask_user` and the lead's
//! agent-control tools). Both the CLI's MCP server (for Claude Code) and Codex's
//! `dynamicTools` use these definitions so the two backends expose the same interface.

use serde_json::{Map, Value, json};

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

/// `ask_user`'s description, shared so the two variants below cannot drift apart.
macro_rules! ask_description {
    () => {
        "Ask the researcher a question and wait for the answer. Use it for every decision \
         that belongs to them: base model, dataset and licence, compute budget, primary \
         metric, anything costly or remote, and whenever the request is ambiguous. Offer \
         2-4 concrete options when you can."
    };
}

/// Codex returns the answer as the tool result, so it needs no `answer` field.
const CODEX_ASK_DESCRIPTION: &str = ask_description!();

/// Claude Code reads the answer from the studio-filled `answer` field.
const ASK_DESCRIPTION: &str = concat!(
    ask_description!(),
    " Leave `answer` empty: the studio fills it in."
);

const STUDIO_FILLED: &str = "Filled in by the studio. Leave empty.";

/// One studio-handled tool: what both MCP and Codex definitions are built from.
struct StudioTool {
    name: &'static str,
    description: &'static str,
    schema: Value,
}

impl StudioTool {
    /// The MCP `tools/list` entry.
    fn mcp_definition(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.schema,
        })
    }

    /// The Codex `dynamicTools` entry: the MCP shape plus `"type": "function"`.
    fn codex_definition(&self) -> Value {
        let mut definition = self.mcp_definition();
        definition["type"] = json!("function");
        definition
    }
}

/// Normalize a bare Assay tool name to the `mcp__rlab__` form used across the studio.
pub fn prefixed_name(bare_name: &str) -> String {
    if bare_name.starts_with("mcp__") {
        bare_name.to_string()
    } else {
        format!("mcp__rlab__{bare_name}")
    }
}

/// MCP definition for `ask_user` (includes the studio-filled `answer` parameter).
pub fn ask_tool_definition() -> Value {
    ask_tool(ASK_DESCRIPTION, true).mcp_definition()
}

/// MCP definitions for the lead's studio-handled tools (include studio-filled `result`).
pub fn studio_lead_tool_definitions() -> Vec<Value> {
    lead_tools(true)
        .iter()
        .map(StudioTool::mcp_definition)
        .collect()
}

/// Codex `dynamicTools` specs for `thread/start`. Workers get `ask_user`; the project
/// lead also gets `message_substep`, `start_substep` and `stop_substep`.
pub fn codex_dynamic_tools(is_lead: bool) -> Vec<Value> {
    let mut tools = vec![ask_tool(CODEX_ASK_DESCRIPTION, false)];
    if is_lead {
        tools.extend(lead_tools(false));
    }
    tools.iter().map(StudioTool::codex_definition).collect()
}

fn ask_tool(description: &'static str, include_answer_field: bool) -> StudioTool {
    let mut properties = Map::new();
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
            json!({ "type": "string", "description": STUDIO_FILLED }),
        );
    }
    StudioTool {
        name: ASK_TOOL,
        description,
        schema: object_schema(properties, &["question"]),
    }
}

fn lead_tools(include_result_field: bool) -> Vec<StudioTool> {
    let mut message_props = substep_properties(include_result_field);
    message_props.insert("message".to_string(), json!({ "type": "string" }));
    let target_props = substep_properties(include_result_field);
    vec![
        StudioTool {
            name: MESSAGE_TOOL,
            description: "Send a substep's agent an instruction from the researcher or from \
                          you. Starts the agent if it is not running.",
            schema: object_schema(message_props, &["substep", "message"]),
        },
        StudioTool {
            name: START_TOOL,
            description: "Start a substep's agent (if its prerequisites have passed).",
            schema: object_schema(target_props.clone(), &["substep"]),
        },
        StudioTool {
            name: STOP_TOOL,
            description: "Stop a substep's agent. Its conversation is kept and can be resumed.",
            schema: object_schema(target_props, &["substep"]),
        },
    ]
}

/// The `substep` parameter every lead tool takes, plus the studio-filled `result`.
fn substep_properties(include_result_field: bool) -> Map<String, Value> {
    let mut properties = Map::new();
    properties.insert(
        "substep".to_string(),
        json!({ "type": "string", "description": "The substep id (or its task id)." }),
    );
    if include_result_field {
        properties.insert(
            "result".to_string(),
            json!({ "type": "string", "description": STUDIO_FILLED }),
        );
    }
    properties
}

fn object_schema(properties: Map<String, Value>, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required
    })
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
        assert!(
            worker[0]["inputSchema"]["properties"]
                .get("answer")
                .is_none()
        );

        let lead = codex_dynamic_tools(true);
        let names: Vec<&str> = lead
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec![ASK_TOOL, MESSAGE_TOOL, START_TOOL, STOP_TOOL]);
        assert!(lead.iter().all(|tool| tool["type"] == "function"));
        assert!(lead[1]["inputSchema"]["properties"].get("result").is_none());
    }

    #[test]
    fn mcp_definitions_carry_studio_filled_fields_and_no_type() {
        let ask = ask_tool_definition();
        assert!(ask.get("type").is_none());
        assert!(ask["inputSchema"]["properties"].get("answer").is_some());
        assert!(
            ask["description"]
                .as_str()
                .unwrap()
                .ends_with("the studio fills it in.")
        );

        let lead = studio_lead_tool_definitions();
        assert_eq!(
            lead[0]["inputSchema"]["required"],
            json!(["substep", "message"])
        );
        assert!(
            lead.iter()
                .all(|tool| { tool["inputSchema"]["properties"].get("result").is_some() })
        );
    }

    #[test]
    fn codex_ask_description_is_the_shared_text_without_the_answer_hint() {
        assert!(ASK_DESCRIPTION.starts_with(CODEX_ASK_DESCRIPTION));
        assert!(!CODEX_ASK_DESCRIPTION.contains("answer` empty"));
    }

    #[test]
    fn prefixed_name_normalizes_bare_names_once() {
        assert_eq!(prefixed_name("ask_user"), ASK_USER_TOOL);
        assert_eq!(prefixed_name(ASK_USER_TOOL), ASK_USER_TOOL);
    }
}
