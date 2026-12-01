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

/// Keep up to `max` characters, preserving line breaks so error messages and commands stay readable.
pub fn clip_text(text: &str, max: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let cut: String = trimmed.chars().take(max).collect();
    format!("{cut}\n…")
}

/// Full input to show when a tool row is expanded, or `None` when the one-line summary says it all.
pub fn tool_input_detail(name: &str, input: &Value, summary: &str) -> Option<String> {
    match name {
        "Bash" => {
            let cmd = input["command"].as_str().unwrap_or_default().trim();
            (cmd.contains('\n') || cmd.chars().count() > 80).then(|| clip_text(cmd, 4000))
        }
        "Read" | "Write" | "Edit" | "MultiEdit" | "NotebookEdit" | "Grep" | "Glob" | "Task"
        | "Agent" | ASK_TOOL | COMPLETE_TOOL | ETA_TOOL | DECISION_TOOL | BLOCKED_TOOL => {
            (summary.contains('\n') || summary.chars().count() > 200)
                .then(|| clip_text(summary, 4000))
        }
        _ => serde_json::to_string_pretty(input)
            .ok()
            .filter(|pretty| pretty != "{}" && pretty != "null")
            .map(|pretty| clip_text(&pretty, 4000)),
    }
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
