//! One-line summaries of agent messages and tool calls, for the chat and the trace.

use std::path::Path;

use serde_json::Value;

use crate::agents::live::{ASK_TOOL, BLOCKED_TOOL, COMPLETE_TOOL};

const ETA_TOOL: &str = "mcp__rlab__update_eta";
const DECISION_TOOL: &str = "mcp__rlab__record_decision";

pub fn first_line(text: &str, max: usize) -> String {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    if line.chars().count() <= max {
        return line.to_string();
    }
    let cut: String = line.chars().take(max).collect();
    format!("{cut}…")
}

/// One line describing a tool call, e.g. the command or the file it touches.
pub fn tool_summary(name: &str, input: &Value, root: &Path) -> String {
    let field = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    match name {
        "Bash" => field("command"),
        "Read" | "Write" | "Edit" | "NotebookEdit" => {
            let path = field("file_path");
            Path::new(&path)
                .strip_prefix(root)
                .map_or(path.clone(), |relative| relative.display().to_string())
        }
        "Grep" | "Glob" => field("pattern"),
        "Task" | "Agent" => format!("{}: {}", field("subagent_type"), field("description")),
        ASK_TOOL => field("question"),
        COMPLETE_TOOL => format!("step {}", field("step")),
        ETA_TOOL => {
            let minutes = input["minutes_left"].as_u64().unwrap_or_default();
            let note = field("note");
            if note.is_empty() {
                format!("{minutes} min left")
            } else {
                format!("{minutes} min left: {note}")
            }
        }
        DECISION_TOOL => field("decision"),
        BLOCKED_TOOL => field("reason"),
        _ => first_line(&input.to_string(), 80),
    }
}
