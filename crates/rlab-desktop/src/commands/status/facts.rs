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
            usage: first_usage(&agents, workspace),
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

/// Usage limits from the first session that reports them, in a stable order so the
/// footer does not flicker between sessions.
fn first_usage(agents: &[AgentFacts], workspace: &Workspace) -> Option<Usage> {
    agents.iter().find_map(|agent| {
        workspace
            .agents
            .live
            .get(&agent.card_id)
            .and_then(|live| live.usage)
    })
}
