//! What an agent is doing right now, in words a researcher can read at a glance.

use std::path::Path;
use std::time::{Duration, Instant};

use super::Agents;
use super::live::{ASK_TOOL, ChatItem, LiveSession};

/// The state of one card's agent, from the researcher's point of view.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentState {
    /// No session has been started.
    NotStarted,
    /// Waiting for a free session slot.
    Queued,
    /// The agent is working on a turn.
    Working { activity: String, since: Instant },
    /// The agent asked something only the researcher can answer.
    NeedsYou,
    /// The plan's usage limit was reached.
    LimitReached,
    /// Stopped until the usage limit resets (Unix seconds).
    Snoozed { until: u64 },
    /// The session is open and waiting for the next message.
    Idle,
    /// The session was stopped or exited.
    Stopped,
}

impl AgentState {
    /// A short headline for the state.
    pub fn headline(&self) -> &str {
        match self {
            AgentState::NotStarted => "Not started",
            AgentState::Queued => "Queued",
            AgentState::Working { activity, .. } => activity,
            AgentState::NeedsYou => "Needs your answer",
            AgentState::LimitReached => "Usage limit reached",
            AgentState::Snoozed { .. } => "Snoozed",
            AgentState::Idle => "Waiting for your message",
            AgentState::Stopped => "Stopped",
        }
    }

    pub fn is_working(&self) -> bool {
        matches!(self, AgentState::Working { .. })
    }

    /// The researcher has to act before anything happens.
    pub fn needs_attention(&self) -> bool {
        matches!(self, AgentState::NeedsYou | AgentState::LimitReached)
    }
}

impl Agents {
    pub fn state(&self, card_id: &str) -> AgentState {
        if self.is_queued(card_id) {
            return AgentState::Queued;
        }
        let Some(live) = self.live.get(card_id) else {
            return AgentState::NotStarted;
        };
        if !live.pending.is_empty() {
            return AgentState::NeedsYou;
        }
        if live.limit_hit {
            return AgentState::LimitReached;
        }
        if let Some(until) = live.snooze_until {
            return AgentState::Snoozed { until };
        }
        match live.busy_since {
            Some(since) => AgentState::Working {
                activity: live.activity(),
                since,
            },
            None if live.running() => AgentState::Idle,
            // Parked while its runs go: between turns, only without a session process.
            None if self.parked.contains(card_id) => AgentState::Idle,
            None => AgentState::Stopped,
        }
    }

    /// Agents that are working or queued: the work a closed studio would cut off.
    pub fn working_cards(&self) -> Vec<String> {
        let mut cards: Vec<String> = self
            .live
            .keys()
            .filter(|card| matches!(self.state(card), AgentState::Working { .. }))
            .cloned()
            .collect();
        cards.extend(self.queue.iter().cloned());
        cards
    }

    /// How many agents are working, and how many wait for the researcher.
    pub fn summary(&self) -> (usize, usize) {
        let states: Vec<AgentState> = self.live.keys().map(|card| self.state(card)).collect();
        let working = states.iter().filter(|state| state.is_working()).count();
        let waiting = states
            .iter()
            .filter(|state| state.needs_attention())
            .count();
        (working, waiting)
    }
}

impl LiveSession {
    /// What the agent is doing in the current turn: its unfinished tool call, or
    /// thinking/writing when no tool is running.
    pub fn activity(&self) -> String {
        match self.chat.last() {
            Some(ChatItem::Tool {
                name,
                summary,
                result: None,
                ..
            }) => describe_tool(name, summary),
            Some(ChatItem::Agent(_)) => "Writing".to_string(),
            _ => "Thinking".to_string(),
        }
    }
}

/// A tool call as a short phrase, e.g. "Reading FinalProjects.pdf".
pub fn describe_tool(name: &str, summary: &str) -> String {
    let file = || {
        let first = summary.lines().next().unwrap_or("").trim();
        Path::new(first).file_name().map_or_else(
            || first.to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    match name {
        "Read" | "NotebookRead" => format!("Reading {}", file()),
        "Write" => format!("Writing {}", file()),
        "Edit" | "MultiEdit" | "NotebookEdit" => format!("Editing {}", file()),
        "Bash" => "Running a command".to_string(),
        "Grep" | "Glob" | "LS" => "Searching the project".to_string(),
        "WebSearch" => "Searching the web".to_string(),
        "WebFetch" => "Reading a web page".to_string(),
        "Task" | "Agent" => "Working with a subagent".to_string(),
        "TodoWrite" => "Updating its task list".to_string(),
        "BashOutput" => "Reading a command's output".to_string(),
        "KillShell" | "KillBash" => "Stopping a command".to_string(),
        "ExitPlanMode" => "Finishing its plan".to_string(),
        tool if tool == ASK_TOOL => "Asking you a question".to_string(),
        tool => {
            let short = tool.rsplit("__").next().unwrap_or(tool);
            describe_rlab_tool(short).map_or_else(
                || format!("Using {}", short.replace('_', " ")),
                str::to_string,
            )
        }
    }
}

/// Assay's own tools (whatever prefix a backend gives them), which the researcher should
/// never see by their internal names.
fn describe_rlab_tool(tool: &str) -> Option<&'static str> {
    let phrase = match tool {
        "propose_flow" => "Submitting the workflow",
        "submit_revision" => "Submitting the change to the workflow",
        "propose_revision" => "Asking for a change to the workflow",
        "complete_step" => "Completing the step",
        "report_blocked" => "Reporting a blocker",
        "update_eta" => "Updating its time estimate",
        "record_decision" => "Recording a decision",
        "message_substep" => "Messaging another substep",
        "start_substep" => "Starting a substep",
        "stop_substep" => "Stopping a substep",
        "substep_details" => "Reading a substep's details",
        "workflow_status" => "Checking the workflow's progress",
        "commit_and_push" => "Committing and pushing the work",
        _ => return None,
    };
    Some(phrase)
}

/// Elapsed time as `45s`, `3m 05s` or `1h 02m`.
pub fn elapsed_label(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_tools_name_the_file() {
        assert_eq!(
            describe_tool("Read", "/home/x/Downloads/FinalProjects (1).pdf"),
            "Reading FinalProjects (1).pdf"
        );
    }

    #[test]
    fn mcp_tools_drop_their_server_prefix() {
        assert_eq!(describe_tool("mcp__papers__lookup", ""), "Using lookup");
        assert_eq!(
            describe_tool("mcp__papers__search_arxiv", ""),
            "Using search arxiv"
        );
    }

    #[test]
    fn rlab_tools_read_as_what_they_do() {
        assert_eq!(
            describe_tool("mcp__rlab__update_eta", "12 min left"),
            "Updating its time estimate"
        );
        assert_eq!(
            describe_tool("mcp__rlab__complete_step", "step work"),
            "Completing the step"
        );
        assert!(!describe_tool("mcp__rlab__something_new", "").contains('_'));
    }

    #[test]
    fn elapsed_time_uses_the_largest_sensible_units() {
        assert_eq!(elapsed_label(Duration::from_secs(45)), "45s");
        assert_eq!(elapsed_label(Duration::from_secs(185)), "3m 05s");
        assert_eq!(elapsed_label(Duration::from_secs(3720)), "1h 02m");
    }
}
