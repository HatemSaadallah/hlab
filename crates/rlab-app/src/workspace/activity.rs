//! Everything going on at once, for the top bar's activity list: agents that need the
//! researcher first, then working agents, running checks and the queue.

use std::time::Instant;

use super::{Selection, Workspace};
use crate::agents::LEAD_ID;
use crate::agents::state::AgentState;

#[derive(Debug, Clone, PartialEq)]
pub enum Activity {
    /// Its agent asked something only the researcher can answer.
    NeedsYou,
    /// Its agent stopped at the usage limit.
    LimitReached,
    Working {
        activity: String,
        since: Instant,
    },
    /// The independent checker is reviewing it.
    Checking,
    /// Waiting for a free session slot.
    Queued,
}

impl Activity {
    pub fn needs_you(&self) -> bool {
        matches!(self, Activity::NeedsYou | Activity::LimitReached)
    }
}

/// Where the researcher finds an agent picked from the activity list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentPlace {
    /// Only in the project chat: the lead.
    Chat,
    /// In the project chat, with its card selected: a planner.
    ChatAndCard,
    /// In its card's feed: a substep.
    Card,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActivityRow {
    /// A card id, or the lead's.
    pub agent: String,
    pub activity: Activity,
}

impl Workspace {
    /// One row per thing going on, most urgent first.
    pub fn activity_rows(&self) -> Vec<ActivityRow> {
        let mut agents: Vec<&String> = self.agents.live.keys().collect();
        agents.sort();
        let mut rows: Vec<ActivityRow> = agents
            .into_iter()
            .filter_map(|agent| {
                let activity = match self.agents.state(agent) {
                    AgentState::NeedsYou => Activity::NeedsYou,
                    AgentState::LimitReached => Activity::LimitReached,
                    AgentState::Working { activity, since } => {
                        Activity::Working { activity, since }
                    }
                    _ => return None,
                };
                Some(ActivityRow {
                    agent: agent.clone(),
                    activity,
                })
            })
            .collect();
        rows.sort_by_key(|row| !row.activity.needs_you());
        let checking = self
            .checks
            .running_cards()
            .into_iter()
            .map(|agent| ActivityRow {
                agent,
                activity: Activity::Checking,
            });
        let queued = self.agents.queue.iter().map(|agent| ActivityRow {
            agent: agent.clone(),
            activity: Activity::Queued,
        });
        rows.extend(checking);
        rows.extend(queued);
        rows
    }

    /// A readable name for the agent working on `agent`.
    pub fn agent_title(&self, agent: &str) -> String {
        if agent == LEAD_ID {
            return "The lead".to_string();
        }
        self.project
            .as_ref()
            .and_then(|project| project.card(agent))
            .map_or_else(|| agent.to_string(), |card| card.meta.title.clone())
    }

    /// Whose conversation the project chat holds: the planner while one is selected and
    /// still planning (planning stays its own conversation), otherwise the lead. Substep
    /// agents talk in their own feed.
    pub fn chat_target(&self) -> String {
        let planner = self.selection.card.as_ref().filter(|card| {
            self.project
                .as_ref()
                .and_then(|project| project.card(card))
                .is_some_and(|card| {
                    rlab_core::project::plan::is_planner(card) && !super::is_discarded_plan(card)
                })
        });
        planner.cloned().unwrap_or_else(|| LEAD_ID.to_string())
    }

    /// Bring `agent`'s conversation in front. The project chat shows the selected
    /// planner rather than the lead, so going to the lead lets go of a planner.
    pub fn focus_agent(&mut self, agent: &str) -> AgentPlace {
        if agent == LEAD_ID {
            if self.chat_target() != LEAD_ID {
                self.selection = Selection::default();
                self.view = None;
                self.plan_draft = None;
            }
            return AgentPlace::Chat;
        }
        self.select_card(agent);
        if self.chat_target() == agent {
            AgentPlace::ChatAndCard
        } else {
            AgentPlace::Card
        }
    }
}
