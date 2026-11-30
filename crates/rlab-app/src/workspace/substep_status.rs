//! What a substep is doing, as one state a screen can show. Its agent's own state ("not
//! started", "stopped") says nothing about a substep that is done, being checked or
//! blocked, nor about an agent that waits on its run or stopped before finishing.

use rlab_core::project::card::Card;
use rlab_core::types::{Gate, GateState, Status};

use super::Workspace;
use super::nudge::{MAX_NUDGES, at_work};
use crate::agents::state::AgentState;

#[derive(Debug, Clone, PartialEq)]
pub enum SubstepStatus {
    /// Nothing about the substep says more than its agent's state.
    Agent(AgentState),
    /// Done; `checked` is false when the researcher skipped its check.
    Done {
        checked: bool,
    },
    BeingChecked,
    WaitingForCheck,
    Blocked,
    /// The card itself waits for a decision (not a question in the chat).
    NeedsDecision,
    Abandoned,
    /// Its agent worked on it before and is not running now.
    Paused,
    /// Its agent ended its turn and waits for these runs.
    WaitingForRuns(Vec<String>),
    /// Its agent ended its turn while the checker reviews its plan before a full run.
    WaitingForPlanReview,
    /// Its agent ended its turn until the substeps it builds on pass their checks.
    WaitingOnPrerequisites,
    /// Its agent ended its turn without finishing, even after Assay asked it to carry on.
    StoppedEarly,
    /// Queued for a session slot for a long time.
    QueuedLong {
        minutes: u64,
    },
    /// Its agent is in a turn but has reported nothing for a long time.
    Quiet {
        minutes: u64,
    },
}

/// How long a substep may wait for a session slot before it is pointed out.
pub const QUEUE_WARNING: std::time::Duration = std::time::Duration::from_secs(10 * 60);
/// How long a working agent may be silent before it is pointed out (a long command can
/// be quiet too, so this only asks the researcher to look).
pub const QUIET_WARNING: std::time::Duration = std::time::Duration::from_secs(20 * 60);

/// Everything the status depends on, gathered by the workspace.
pub struct SubstepFacts<'a> {
    pub card: &'a Card,
    pub state: AgentState,
    pub running: bool,
    pub check_running: bool,
    pub worked_on: bool,
    pub runs: Vec<String>,
    /// Its plan is being reviewed now.
    pub plan_review: bool,
    /// Substeps it builds on have not all passed yet.
    pub prerequisites_pending: bool,
    pub nudges: u32,
    /// How long it has waited for a session slot, while queued.
    pub queued_for: Option<std::time::Duration>,
    /// How long its working agent has been silent.
    pub quiet_for: Option<std::time::Duration>,
}

pub fn substep_status(facts: SubstepFacts) -> SubstepStatus {
    if !facts.running
        && let Some(status) = settled_status(&facts)
    {
        return status;
    }
    if facts.state == AgentState::Idle && at_work(facts.card) {
        if !facts.runs.is_empty() {
            return SubstepStatus::WaitingForRuns(facts.runs);
        }
        if facts.plan_review {
            return SubstepStatus::WaitingForPlanReview;
        }
        if facts.prerequisites_pending {
            return SubstepStatus::WaitingOnPrerequisites;
        }
        if facts.nudges >= MAX_NUDGES {
            return SubstepStatus::StoppedEarly;
        }
    }
    let minutes = |waited: std::time::Duration| waited.as_secs() / 60;
    match (&facts.state, facts.queued_for, facts.quiet_for) {
        (AgentState::Queued, Some(waited), _) if waited >= QUEUE_WARNING => {
            return SubstepStatus::QueuedLong {
                minutes: minutes(waited),
            };
        }
        (AgentState::Working { .. }, _, Some(quiet)) if quiet >= QUIET_WARNING => {
            return SubstepStatus::Quiet {
                minutes: minutes(quiet),
            };
        }
        _ => {}
    }
    SubstepStatus::Agent(facts.state)
}

/// The status of a substep with no running agent, when the substep says more.
fn settled_status(facts: &SubstepFacts) -> Option<SubstepStatus> {
    let status = match facts.card.meta.status {
        Status::Done => {
            let skipped = facts.card.meta.gates.get(&Gate::G4) == Some(&GateState::Skipped);
            SubstepStatus::Done { checked: !skipped }
        }
        Status::Check if facts.check_running => SubstepStatus::BeingChecked,
        Status::Check => SubstepStatus::WaitingForCheck,
        Status::Blocked => SubstepStatus::Blocked,
        Status::NeedsYou => SubstepStatus::NeedsDecision,
        Status::Abandoned => SubstepStatus::Abandoned,
        _ if facts.state == AgentState::NotStarted && facts.worked_on => SubstepStatus::Paused,
        _ => return None,
    };
    Some(status)
}

/// The one start/stop control a substep offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    /// Take it out of the queue.
    Cancel,
    Stop,
    Start,
}

impl Workspace {
    fn card_of(&self, task: &str) -> Option<&Card> {
        self.project.as_ref()?.card(task)
    }

    /// Cards with a run still going, as the run monitor last saw.
    pub fn cards_with_runs_going(&self) -> std::collections::HashSet<String> {
        self.monitor
            .iter()
            .flat_map(|monitor| &monitor.running)
            .map(|(card, _)| card.clone())
            .collect()
    }

    /// Cards whose plan the checker is reviewing, as the run monitor last saw.
    pub fn cards_with_plan_reviews(&self) -> std::collections::HashSet<String> {
        self.monitor
            .iter()
            .flat_map(|monitor| &monitor.reviewing)
            .cloned()
            .collect()
    }

    pub fn substep_status(&self, task: &str) -> SubstepStatus {
        let state = self.agents.state(task);
        let Some(card) = self.card_of(task) else {
            return SubstepStatus::Agent(state);
        };
        let runs = self.monitor.as_ref().map_or_else(Vec::new, |monitor| {
            monitor
                .running_runs(task)
                .into_iter()
                .map(str::to_string)
                .collect()
        });
        substep_status(SubstepFacts {
            card,
            state,
            running: self.agent_running(task),
            check_running: self.checks.is_running(task),
            worked_on: self.worked_on.contains(task),
            runs,
            plan_review: self
                .monitor
                .as_ref()
                .is_some_and(|monitor| monitor.reviewing.iter().any(|card| card == task)),
            prerequisites_pending: self.waiting_on_prerequisites.contains(task),
            nudges: self.agents.live.get(task).map_or(0, |live| live.nudges),
            queued_for: self.agents.queued_for(task),
            quiet_for: self.agents.quiet_for(task),
        })
    }

    /// Done or with the checker, and no agent running: starting it, or a plain note,
    /// would only wake an agent with nothing to do on this step.
    pub fn substep_settled(&self, task: &str) -> bool {
        let status = self.card_of(task).map(|card| card.meta.status);
        !self.agent_running(task) && matches!(status, Some(Status::Done | Status::Check))
    }

    /// A done substep with no agent running can be reopened with notes.
    pub fn can_reopen(&self, task: &str) -> bool {
        let status = self.card_of(task).map(|card| card.meta.status);
        !self.agent_running(task) && status == Some(Status::Done)
    }

    /// Cancel while queued, Stop while running, otherwise Start; nothing once settled.
    pub fn substep_toggle(&self, task: &str) -> Option<Toggle> {
        if self.substep_settled(task) {
            return None;
        }
        let toggle = if self.agents.is_queued(task) {
            Toggle::Cancel
        } else if self.agent_running(task) {
            Toggle::Stop
        } else {
            Toggle::Start
        };
        Some(toggle)
    }
}
