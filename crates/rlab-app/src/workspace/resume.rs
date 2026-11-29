//! Picking work up again: agents cut off when Assay closed, and "Resume all agents" for
//! stopped, snoozed, idle and ready-but-unstarted substeps; and "Stop all agents".

use rlab_core::types::{AgentBackend, Status};

use super::Workspace;
use crate::agents::state::AgentState;
use crate::agents::{AgentCommand, LEAD_ID};

/// What "Resume all agents" did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ResumeOutcome {
    /// Agents started, nudged or queued.
    pub resumed: usize,
    /// Agents left alone because their backend is at its usage limit.
    pub at_limit: Vec<(String, AgentBackend)>,
}

impl Workspace {
    /// Resume `cards`, which were working when Assay last closed. Cards that could not be
    /// started stay on the list.
    pub fn resume_interrupted(&mut self, cards: &[String]) {
        for card in cards {
            self.release_hold(card);
            self.command(card, resume_after_close());
        }
        let started = self.started_or_queued(cards);
        self.interrupted.settle(&started);
    }

    /// The researcher asked for this substep to work again.
    fn release_hold(&mut self, card: &str) {
        if let Some(error) = self.agents.release_hold(
            &self.root,
            card,
            rlab_core::project::decisions::Author::Researcher,
        ) {
            self.error = Some(error);
        }
    }

    /// Forget the interrupted work without resuming it.
    pub fn dismiss_interrupted(&mut self) {
        let all = self.interrupted.pending.clone();
        self.interrupted.settle(&all);
    }

    /// Cards that can be resumed or started now: interrupted sessions, stopped/snoozed/idle
    /// live sessions for unfinished work, and ready unfinished workflow substeps.
    pub fn resumable_agents(&self) -> Vec<String> {
        let mut cards: Vec<String> = Vec::new();
        let candidates = self
            .interrupted
            .pending
            .iter()
            .filter(|card| !self.is_active_or_waiting(card) && self.is_unfinished(card))
            .cloned()
            .chain(self.resumable_live())
            .chain(self.ready_unstarted());
        for card in candidates {
            if !cards.contains(&card) {
                cards.push(card);
            }
        }
        cards
    }

    /// Resume every interrupted, stopped, snoozed, idle, or ready workflow agent, except
    /// those whose backend is at its usage limit.
    pub fn resume_all_agents(&mut self) -> ResumeOutcome {
        let settings = match rlab_core::project::settings::load(&self.root) {
            Ok(settings) => settings,
            Err(err) => {
                self.error = Some(format!("Cannot resume agents: {err}"));
                return ResumeOutcome::default();
            }
        };
        let mut outcome = ResumeOutcome::default();
        let mut attempted = Vec::new();
        for card in self.resumable_agents() {
            let backend = match self.agents.live.get(&card).filter(|live| live.running()) {
                Some(live) => live.backend(),
                None => self.agents.backend_to_start(settings.backend_for(&card)),
            };
            if self.agents.backend_at_limit(backend) {
                outcome.at_limit.push((card, backend));
                continue;
            }
            let interrupted = self.interrupted.pending.contains(&card);
            let command = if interrupted {
                self.release_hold(&card);
                resume_after_close()
            } else {
                AgentCommand::Continue
            };
            self.command(&card, command);
            attempted.push(card);
        }
        let started = self.started_or_queued(&attempted);
        outcome.resumed = started.len();
        self.interrupted.settle(&started);
        outcome
    }

    /// Agents "Stop all agents" would stop: running, or waiting for a session slot.
    pub fn active_agents(&self) -> usize {
        let running = self
            .agents
            .live
            .values()
            .filter(|live| live.running())
            .count();
        let queued = self
            .agents
            .queue
            .iter()
            .filter(|card| {
                !self
                    .agents
                    .live
                    .get(*card)
                    .is_some_and(|live| live.running())
            })
            .count();
        running + queued
    }

    /// Stop every agent, the lead and the planner included, and every agent waiting for
    /// a slot, so none of them starts once the others free their slots. Each one is held
    /// until someone starts it. Returns how many were running or waiting.
    pub fn stop_all_agents(&mut self) -> usize {
        let stopped = self.active_agents();
        let mut cards: Vec<String> = self.agents.live.keys().cloned().collect();
        for queued in &self.agents.queue {
            if !cards.contains(queued) {
                cards.push(queued.clone());
            }
        }
        for card in &cards {
            self.command(card, AgentCommand::Stop);
        }
        stopped
    }

    /// The cards among `cards` whose agent is now running or waiting for a slot.
    fn started_or_queued(&self, cards: &[String]) -> Vec<String> {
        cards
            .iter()
            .filter(|card| {
                self.agents.is_queued(card)
                    || self
                        .agents
                        .live
                        .get(*card)
                        .is_some_and(|live| live.running())
            })
            .cloned()
            .collect()
    }

    fn is_active_or_waiting(&self, card: &str) -> bool {
        matches!(
            self.agents.state(card),
            AgentState::Working { .. } | AgentState::NeedsYou | AgentState::Queued
        )
    }

    fn is_unfinished(&self, card: &str) -> bool {
        card == LEAD_ID
            || self
                .project
                .as_ref()
                .and_then(|project| project.card(card))
                .is_some_and(|card| matches!(card.meta.status, Status::Plan | Status::Implement))
    }

    /// Live sessions for unfinished work that are stopped, snoozed or idle, sorted.
    fn resumable_live(&self) -> Vec<String> {
        let mut cards: Vec<String> = self
            .agents
            .live
            .iter()
            .filter(|(id, live)| {
                !self.agents.is_queued(id)
                    && self.is_unfinished(id)
                    && (!live.running()
                        || live.snooze_until.is_some()
                        || (id.as_str() != LEAD_ID && live.is_idle()))
            })
            .map(|(id, _)| id.clone())
            .collect();
        cards.sort();
        cards
    }

    /// Ready workflow substeps with unfinished cards and no active agent.
    fn ready_unstarted(&self) -> Vec<String> {
        let (Some(project), Some(workflow)) = (&self.project, &self.workflow) else {
            return Vec::new();
        };
        let completed = workflow.completed(project);
        workflow
            .ready_substeps(&completed)
            .filter_map(|step| workflow.task_of(&step.id))
            .filter(|card_id| {
                project.card(card_id).is_some_and(|card| {
                    matches!(card.meta.status, Status::Plan | Status::Implement)
                }) && !self.is_active_or_waiting(card_id)
            })
            .map(str::to_string)
            .collect()
    }
}

fn resume_after_close() -> AgentCommand {
    AgentCommand::StartAutomatic {
        message: crate::interrupted::RESUME_MESSAGE.to_string(),
        shown: "Assay was closed while this agent worked; Assay resumed it.".to_string(),
    }
}
