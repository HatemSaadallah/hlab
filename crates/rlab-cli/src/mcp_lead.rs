//! The project lead's tools: reading where the workflow stands, and acting on other
//! agents. Reads and commits happen here; acting on other agents happens in the studio,
//! which owns them: the studio sees the call as a permission prompt, carries it out, and
//! returns the outcome in the call's `result` field.

use rlab_core::git;
use rlab_core::project::decisions;
use rlab_core::project::plan::report;
use serde_json::{Value, json};

use crate::mcp::{Context, tool_text};

pub const STATUS_TOOL: &str = "workflow_status";
pub const DETAILS_TOOL: &str = "substep_details";
pub const MESSAGE_TOOL: &str = "message_substep";
pub const START_TOOL: &str = "start_substep";
pub const STOP_TOOL: &str = "stop_substep";
pub const COMMIT_TOOL: &str = "commit_and_push";

pub fn is_lead(context: &Context) -> bool {
    context.card.as_deref() == Some(rlab_core::agent::LEAD_ID)
}

pub fn definitions() -> Vec<Value> {
    let substep = json!({ "type": "string", "description": "The substep id (or its task id)." });
    let result =
        json!({ "type": "string", "description": "Filled in by the studio. Leave empty." });
    vec![
        json!({
            "name": STATUS_TOOL,
            "description": "Every substep of the approved workflow: status, what it waits on, latest event.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": DETAILS_TOOL,
            "description": "One substep: its request, recent events and latest checker verdict.",
            "inputSchema": { "type": "object", "properties": { "substep": substep }, "required": ["substep"] }
        }),
        json!({
            "name": MESSAGE_TOOL,
            "description": "Send a substep's agent an instruction from the researcher or from you. Starts the agent if it is not running.",
            "inputSchema": {
                "type": "object",
                "properties": { "substep": substep, "message": { "type": "string" }, "result": result },
                "required": ["substep", "message"]
            }
        }),
        json!({
            "name": START_TOOL,
            "description": "Start a substep's agent (if its prerequisites have passed).",
            "inputSchema": { "type": "object", "properties": { "substep": substep, "result": result }, "required": ["substep"] }
        }),
        json!({
            "name": STOP_TOOL,
            "description": "Stop a substep's agent. Its conversation is kept and can be resumed.",
            "inputSchema": { "type": "object", "properties": { "substep": substep, "result": result }, "required": ["substep"] }
        }),
        json!({
            "name": COMMIT_TOOL,
            "description": "Commit all changes in the project with a message, and push if asked.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "message": { "type": "string", "description": "The commit message." },
                    "push": { "type": "boolean", "description": "Push after committing." }
                },
                "required": ["message"]
            }
        }),
    ]
}

/// Handle a lead tool call, or `None` when `name` is not one.
pub fn call(context: &Context, name: &str, params: &Value) -> Option<Value> {
    if !is_lead(context) {
        return None;
    }
    let root = context.project.as_ref()?;
    let argument = |field: &str| {
        params
            .pointer(&format!("/arguments/{field}"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let reply = match name {
        STATUS_TOOL => text_or_error(report::workflow_status(root)),
        DETAILS_TOOL => text_or_error(report::substep_details(root, &argument("substep"))),
        MESSAGE_TOOL | START_TOOL | STOP_TOOL => studio_result(&argument("result")),
        COMMIT_TOOL => {
            let push = params
                .pointer("/arguments/push")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            commit(root, &argument("message"), push)
        }
        _ => return None,
    };
    Some(reply)
}

fn text_or_error(result: rlab_core::Result<String>) -> Value {
    match result {
        Ok(text) => tool_text(&text, false),
        Err(err) => tool_text(&err.to_string(), true),
    }
}

fn studio_result(result: &str) -> Value {
    if result.is_empty() {
        return tool_text(
            "The studio did not carry this out; it only works inside rlab studio.",
            true,
        );
    }
    tool_text(result, false)
}

fn commit(root: &std::path::Path, message: &str, push: bool) -> Value {
    if message.is_empty() {
        return tool_text("Give a commit message.", true);
    }
    let hash = match git::commit_everything(root, message) {
        Ok(hash) => hash,
        Err(err) => return tool_text(&format!("Commit failed: {err}"), true),
    };
    let entry = decisions::Entry {
        author: decisions::Author::Lead,
        task: None,
        what: &format!("Committed {hash}: {message}"),
        why: None,
    };
    if let Err(err) = decisions::record(root, &entry) {
        return tool_text(
            &format!("Committed {hash}, but the decision log failed: {err}"),
            true,
        );
    }
    if !push {
        return tool_text(&format!("Committed {hash}."), false);
    }
    match git::push(root) {
        Ok(_) => tool_text(&format!("Committed and pushed {hash}."), false),
        Err(err) => tool_text(&format!("Committed {hash}; the push failed: {err}"), true),
    }
}
