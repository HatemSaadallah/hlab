//! What the footer needs from the workspace, copied out in one quick job on the engine
//! thread. Building the footer from plain data keeps the engine free and lets the rules
//! be tested without starting agent processes.

use std::path::PathBuf;

use rlab_app::agents::LEAD_ID;
use rlab_app::agents::backends::Fallback;
use rlab_app::eta::Eta;
use rlab_app::workspace::Workspace;
use rlab_core::agent::protocol::Usage;
use rlab_core::types::AgentBackend;

/// One agent session as the footer sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentFacts {
    pub card_id: String,
    pub running: bool,
    /// In the middle of a turn.
    pub working: bool,
    pub backend: AgentBackend,
    /// A model asked for but not yet confirmed by the session.
    pub requested_model: Option<String>,
    /// The model the session reported when it connected.
    pub running_model: Option<String>,
    /// "Switches to Codex when this turn ends", while a switch waits.
    pub pending_switch: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceFacts {
    pub root: PathBuf,
    pub has_project: bool,
    /// The selected card and its title.
    pub selected: Option<(String, String)>,
    pub agents: Vec<AgentFacts>,
    pub fallback: Option<Fallback>,
    pub usage: Option<Usage>,
    pub has_workflow: bool,
    pub eta: Option<Eta>,
    pub eta_error: Option<String>,
}

impl WorkspaceFacts {
    pub fn of(workspace: &Workspace) -> WorkspaceFacts {
        let selected = workspace.selection.card.clone().map(|card_id| {
            let title = card_title(workspace, &card_id);
            (card_id, title)
        });
        let mut agents: Vec<AgentFacts> = workspace
            .agents
            .live
            .values()
            .map(|live| AgentFacts {
                card_id: live.card_id.clone(),
                running: live.running(),
                working: live.busy_since.is_some(),
                backend: live.backend(),
                requested_model: live.requested_model.clone(),
                running_model: live.running_model.clone(),
                pending_switch: live.deferred.as_ref().map(|deferred| deferred.describe()),
            })
            .collect();
        agents.sort_by(|a, b| a.card_id.cmp(&b.card_id));
        WorkspaceFacts {
            root: workspace.root.clone(),
            has_project: workspace.has_project(),
            selected,
            usage: workspace_claude_usage(workspace),
            agents,
            fallback: workspace.agents.active_fallback(),
            has_workflow: workspace.workflow.is_some(),
            eta: workspace.eta.eta.clone(),
            eta_error: workspace.eta.error.clone(),
        }
    }

    pub fn agent(&self, card_id: &str) -> Option<&AgentFacts> {
        self.agents.iter().find(|agent| agent.card_id == card_id)
    }

    /// The running session for `card_id`, if any.
    pub fn running(&self, card_id: &str) -> Option<&AgentFacts> {
        self.agent(card_id).filter(|agent| agent.running)
    }

    /// The selected card, unless it is the lead (which has its own popover).
    pub fn selected_substep(&self) -> Option<&(String, String)> {
        self.selected
            .as_ref()
            .filter(|(card_id, _)| card_id != LEAD_ID)
    }
}

fn card_title(workspace: &Workspace, card_id: &str) -> String {
    if card_id == LEAD_ID {
        return "Project lead".to_string();
    }
    workspace
        .project
        .as_ref()
        .and_then(|project| project.card(card_id))
        .map_or_else(|| card_id.to_string(), |card| card.meta.title.clone())
}

/// Claude's usage limits from what the open sessions reported.
pub fn workspace_claude_usage(workspace: &Workspace) -> Option<Usage> {
    let reports = workspace
        .agents
        .live
        .values()
        .map(|live| (live.card_id.as_str(), live.backend(), live.usage));
    claude_usage(reports)
}

/// The usage shown as Claude's: only Claude sessions count, since Codex and AGY report
/// their own accounts' limits. A report with either window beats one with neither, then
/// the first card wins, so the meter does not flicker between sessions.
pub fn claude_usage<'a>(
    reports: impl IntoIterator<Item = (&'a str, AgentBackend, Option<Usage>)>,
) -> Option<Usage> {
    reports
        .into_iter()
        .filter(|(_, backend, _)| *backend == AgentBackend::Claude)
        .filter_map(|(card_id, _, usage)| usage.map(|usage| (card_id, usage)))
        .min_by_key(|(card_id, usage)| {
            let windowless = usage.five_hour.is_none() && usage.seven_day.is_none();
            (windowless, *card_id)
        })
        .map(|(_, usage)| usage)
}

#[cfg(test)]
mod tests {
    use rlab_core::agent::LimitStatus;

    use super::*;

    fn usage(five_hour: Option<f64>) -> Usage {
        Usage {
            status: LimitStatus::Allowed,
            resets_at: 0,
            five_hour,
            seven_day: five_hour,
        }
    }

    #[test]
    fn only_claude_sessions_give_claudes_usage() {
        let reports = [
            ("a-codex", AgentBackend::Codex, Some(usage(Some(0.9)))),
            ("b-agy", AgentBackend::Agy, Some(usage(None))),
            ("c-claude", AgentBackend::Claude, Some(usage(Some(0.2)))),
        ];
        assert_eq!(claude_usage(reports).unwrap().five_hour, Some(0.2));
        let others = [("a-codex", AgentBackend::Codex, Some(usage(Some(0.9))))];
        assert_eq!(claude_usage(others), None);
    }

    #[test]
    fn a_report_with_windows_beats_one_without_then_the_first_card_wins() {
        let reports = [
            ("z", AgentBackend::Claude, Some(usage(Some(0.4)))),
            ("a", AgentBackend::Claude, Some(usage(None))),
            ("m", AgentBackend::Claude, Some(usage(Some(0.7)))),
        ];
        assert_eq!(claude_usage(reports).unwrap().five_hour, Some(0.7));
    }
}
