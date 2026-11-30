//! Agent sessions for cards: starting, queueing within the session limit, the
//! researcher's commands, and feeding session events into the trace.

mod backend_switch;
pub mod backends;
pub mod held;
mod lead;
mod limits;
pub mod live;
pub mod questions;
mod session_commands;
mod starting;
pub mod state;
pub mod summaries;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use rlab_core::project::decisions::Author;

use rlab_core::checker::plan_review::{PlanOutcome, PlanReview};
use rlab_core::project::Project;
use rlab_core::project::card::Card;

use crate::Waker;
use backends::BackendState;
use live::{AgentBinaries, ChatItem, LiveSession};
use rlab_core::types::{AgentBackend, Effort, Model, Status};

const KICKOFF: &str = "Begin work on this card from its current step.";
/// What an agent is told when it should pick its work up again.
pub const CONTINUE: &str = "Continue where you left off.";
/// Sent after the researcher stops a turn to change the agent's model.
pub const CONTINUE_ON_NEW_MODEL: &str = "The researcher switched you to another model while you were working, which stopped your last step. Continue where you left off.";
const RESUME_AFTER_LIMIT: &str = "The usage limit has reset. Continue where you left off.";
/// Margin after the reported reset time before resuming.
const SNOOZE_MARGIN_SECS: u64 = 60;

pub use rlab_core::agent::LEAD_ID;

/// Prompt used when resuming an unfinished work card without an explicit researcher note.
/// If the card's most recent independent check failed, includes its blocking/major findings.
pub fn resume_prompt_for(root: &Path, card: &Card) -> String {
    if card.meta.status == Status::Implement
        && let Ok(Some(record)) = rlab_core::checker::latest_record(root, &card.meta.id)
        && !record.passed
    {
        return rlab_core::agent::harness_policy::remediation_prompt(
            &card.meta.id,
            &card.meta.step,
            &record,
        );
    }
    CONTINUE.to_string()
}

/// Something the researcher asked the card's agent to do.
#[derive(Clone)]
pub enum AgentCommand {
    Start,
    /// Start with the researcher's own first instruction.
    StartWith(String),
    /// Start (or message, when running) with something Assay wrote; the chat shows `shown`.
    StartAutomatic {
        message: String,
        shown: String,
    },
    /// Pick the work up again: nudge an idle agent, or start a stopped one (with the
    /// kickoff if it never ran).
    Continue,
    /// Start agents for every unfinished child card of a sweep.
    StartSweep,
    Stop,
    Interrupt,
    Send(String),
    /// Answer the oldest pending request; `answer` is set for `ask_user` questions.
    Resolve {
        allow: bool,
        answer: Option<String>,
    },
    SwitchModel(Model),
    /// Switch a Codex or AGY session to a specific model id (or blank for default).
    SwitchBackendModel(Option<String>),
    /// Switch the model while the agent works, without waiting for its turn to end:
    /// Claude takes the new model from its next step; Codex and AGY stop the turn and
    /// carry on with the new model.
    SwitchModelNow(Model),
    /// [`AgentCommand::SwitchModelNow`] for a Codex or AGY model id (blank: default).
    SwitchBackendModelNow(Option<String>),
    SwitchEffort(Effort),
    /// Move this card's session to another backend (after its settings were saved).
    SwitchBackend(AgentBackend),
    /// Continue this card, and every agent on its backend that hit the usage limit, on
    /// another backend until the limit resets.
    ContinueWith(AgentBackend),
    /// End a "continue with" fallback early and move agents back.
    EndFallback,
    Snooze,
    CancelSnooze,
}

/// A first message for an agent that is about to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstPrompt {
    /// The researcher's words, shown as theirs.
    Researcher(String),
    /// Assay's message; the chat shows `shown` as a notice.
    Automatic { message: String, shown: String },
}

/// What agent operations need from the workspace.
pub struct AgentContext<'a> {
    pub root: &'a Path,
    pub project: Option<&'a Project>,
    pub waker: &'a Waker,
}

impl AgentContext<'_> {
    fn wake(&self) -> impl Fn() + Send + 'static {
        let waker = self.waker.clone();
        move || waker()
    }

    fn step_of(&self, card_id: &str) -> Option<(PathBuf, String)> {
        let project = self.project?;
        if card_id == LEAD_ID {
            return Some((project.trace_path(LEAD_ID), "lead".to_string()));
        }
        let card = project.card(card_id)?;
        Some((project.trace_path(card_id), card.meta.step.clone()))
    }
}

#[derive(Default)]
pub struct Agents {
    pub live: HashMap<String, LiveSession>,
    /// Cards waiting for a free agent slot (`[agents] max_sessions`).
    pub queue: VecDeque<String>,
    /// When each queued card joined the queue.
    pub queued_since: HashMap<String, std::time::Instant>,
    /// First instructions for cards whose agent is about to start.
    pub first_prompts: HashMap<String, FirstPrompt>,
    /// A model chosen in the panel for new sessions, overriding the project setting.
    pub panel_model: Option<Model>,
    /// The programs sessions run (tests point these at stand-ins).
    pub binaries: AgentBinaries,
    /// The usage-limit fallback and the backend each agent last ran on.
    pub backends: BackendState,
    /// Substeps stopped on purpose; Assay does not start them by itself.
    pub held: held::Held,
    /// Agents that gave their slot to a queued one while waiting between turns for their
    /// runs. They count as idle, and the end of one of their runs queues them again.
    pub parked: HashSet<String>,
}

impl Agents {
    /// Running substep and planner agents. The lead is not substep work, so it never
    /// takes one of the `[agents] max_sessions` slots.
    pub fn running_count(&self) -> usize {
        self.live
            .iter()
            .filter(|(id, live)| id.as_str() != LEAD_ID && live.running())
            .count()
    }

    pub fn waiting_count(&self) -> usize {
        self.live
            .values()
            .filter(|live| !live.pending.is_empty())
            .count()
    }

    pub fn limit_reached(&self) -> bool {
        self.live
            .values()
            .any(|live| live.limit_hit && live.snooze_until.is_none())
    }

    /// Stop holds a substep; an explicit start releases it.
    fn update_hold(
        &mut self,
        root: &Path,
        card_id: &str,
        command: &AgentCommand,
    ) -> Option<String> {
        let result = match command {
            AgentCommand::Stop => self.held.hold(root, card_id),
            AgentCommand::Start | AgentCommand::StartWith(_) | AgentCommand::Continue => {
                return self.release_hold(root, card_id, Author::Researcher);
            }
            _ => Ok(()),
        };
        result
            .err()
            .map(|err| format!("Cannot record whether {card_id} is on hold: {err}"))
    }

    /// Release a hold for a start the researcher or the lead asked for by other means
    /// (resuming interrupted work, the lead messaging a stopped substep).
    /// An explicit start, by `by`: release the hold, and a card its agent had reported
    /// blocked is worked on again (otherwise it showed "Blocked" while its agent worked).
    pub fn release_hold(&mut self, root: &Path, card_id: &str, by: Author) -> Option<String> {
        if let Err(err) = self.held.release(root, card_id) {
            return Some(format!("Cannot record whether {card_id} is on hold: {err}"));
        }
        rlab_core::workflow::unblock(root, card_id, by)
            .err()
            .map(|err| format!("Cannot mark {card_id} as worked on again: {err}"))
    }

    pub fn is_queued(&self, card_id: &str) -> bool {
        self.queue.iter().any(|queued| queued == card_id)
    }

    pub fn discard(&mut self, card_id: &str) {
        self.live.remove(card_id);
        self.queue.retain(|queued| queued != card_id);
        self.first_prompts.remove(card_id);
    }

    /// Carry out a command for a card. Errors that concern the whole workspace are returned.
    pub fn apply(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        command: AgentCommand,
    ) -> Option<String> {
        // A hold that cannot be written is reported, but never keeps a stop from stopping.
        let hold_error = self.update_hold(ctx.root, card_id, &command);
        if self.held.contains(card_id) && matches!(command, AgentCommand::StartAutomatic { .. }) {
            // Assay's own follow-ups (e.g. check findings) wait for an explicit start.
            return hold_error;
        }
        let outcome = match command {
            AgentCommand::Start => self.request_start(ctx, card_id),
            AgentCommand::StartWith(prompt) => {
                let shown = ChatItem::User(prompt.clone());
                self.start_or_send(ctx, card_id, FirstPrompt::Researcher(prompt), shown)
            }
            AgentCommand::StartAutomatic { message, shown } => {
                let item = ChatItem::Notice {
                    text: shown.clone(),
                    error: false,
                };
                let prompt = FirstPrompt::Automatic { message, shown };
                self.start_or_send(ctx, card_id, prompt, item)
            }
            AgentCommand::Continue => self.continue_work(ctx, card_id),
            AgentCommand::Stop => {
                self.queue.retain(|queued| queued != card_id);
                self.first_prompts.remove(card_id);
                if let Some(live) = self.live.get_mut(card_id) {
                    live.stop();
                }
                None
            }
            AgentCommand::StartSweep => self.start_sweep_children(ctx, card_id),
            AgentCommand::SwitchBackend(target) => self.switch_backend(ctx, card_id, target),
            AgentCommand::ContinueWith(target) => self.continue_with_backend(ctx, card_id, target),
            AgentCommand::EndFallback => self.end_fallback(ctx, live::SwitchReason::Researcher),
            other => {
                self.apply_to_session(ctx, card_id, other);
                None
            }
        };
        outcome.or(hold_error)
    }

    /// Give a running agent `prompt` (once it is free), or start it with `prompt`.
    fn start_or_send(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        prompt: FirstPrompt,
        shown: ChatItem,
    ) -> Option<String> {
        if let Some(live) = self.live.get_mut(card_id)
            && live.running()
        {
            let message = match prompt {
                FirstPrompt::Researcher(text) => text,
                FirstPrompt::Automatic { message, .. } => message,
            };
            live.send_when_free(message, shown);
            return None;
        }
        self.first_prompts.insert(card_id.to_string(), prompt);
        self.request_start(ctx, card_id)
    }

    fn continue_work(&mut self, ctx: &AgentContext, card_id: &str) -> Option<String> {
        let prompt = ctx
            .project
            .and_then(|project| project.card(card_id))
            .map_or_else(
                || CONTINUE.to_string(),
                |card| resume_prompt_for(ctx.root, card),
            );
        if let Some(live) = self.live.get_mut(card_id)
            && live.running()
        {
            if live.is_idle() {
                live.send_automatic(&prompt, "Assay asked the agent to continue.");
            }
            return None;
        }
        self.request_start(ctx, card_id)
    }

    /// Free session slots held by agents between turns whose cards moved to review or
    /// finished. A session stopped by its usage limit counts too: it does no work, and
    /// keeping its slot would leave the queue stuck behind it.
    pub fn release_inactive_slots(
        &mut self,
        project: &Project,
        runs_going: &HashSet<String>,
    ) -> usize {
        // Waiting on runs (hours on a cluster) is no reason to keep a slot from an agent
        // that could work now, but parking costs a restart, so only when one is queued.
        let someone_queued = !self.queue.is_empty();
        let mut released = 0;
        for (card_id, live) in &mut self.live {
            if card_id == LEAD_ID || !live.between_turns() {
                continue;
            }
            let inactive = project.card(card_id).is_some_and(|card| {
                matches!(
                    card.meta.status,
                    Status::Check | Status::Done | Status::Abandoned
                )
            });
            let parks = !inactive
                && someone_queued
                && runs_going.contains(card_id)
                && live.is_idle()
                && live.outbox.is_empty();
            if inactive || parks {
                live.release_slot();
                released += 1;
            }
            if parks {
                live.notice(
                    "Gave its session slot to a waiting substep while its runs go; Assay starts it again when a run ends.",
                    false,
                );
                self.parked.insert(card_id.clone());
            }
        }
        released
    }

    /// How long `card_id` has waited for a session slot, while it is queued.
    pub fn queued_for(&self, card_id: &str) -> Option<std::time::Duration> {
        if !self.is_queued(card_id) {
            return None;
        }
        self.queued_since
            .get(card_id)
            .map(std::time::Instant::elapsed)
    }

    /// How long a working agent has been silent: no event since its last one.
    pub fn quiet_for(&self, card_id: &str) -> Option<std::time::Duration> {
        let live = self.live.get(card_id)?;
        live.busy_since?;
        let since = live.last_event.or(live.busy_since)?;
        Some(since.elapsed())
    }

    /// Tell a card's agent that one of its runs ended.
    pub fn run_finished(&mut self, card_id: &str, run: &str, code: i32) {
        let finished = format!("Run {run} finished with exit code {code}.");
        let message = format!(
            "{finished} Read its log (`rlab logs {card_id} {run}`) and metrics \
             (`rlab metrics summary {card_id} {run}`), then continue with the current step."
        );
        self.wake_after(card_id, &finished, message, code != 0);
    }

    /// Tell a card's agent that its plan review ended, and what to do next.
    pub fn plan_review_finished(&mut self, card_id: &str, review: &PlanReview) {
        let (finished, next) = match review.outcome {
            PlanOutcome::Passed => (
                format!("{}.", review.summary()),
                "Start the full run now with the same `rlab run` command.".to_string(),
            ),
            PlanOutcome::Unavailable => (
                format!("{}: no checker could answer.", review.summary()),
                "The full run may start without it: start it now with the same `rlab run` \
                 command."
                    .to_string(),
            ),
            PlanOutcome::Failed => {
                let findings: Vec<String> = review
                    .blocking()
                    .iter()
                    .map(|finding| {
                        format!(
                            "- {:?} {}: {}",
                            finding.severity, finding.file, finding.message
                        )
                    })
                    .collect();
                (
                    format!("{}.", review.summary()),
                    format!(
                        "Its findings:\n{}\nChange the plan to fix them, then start the full \
                         run again: Assay reviews the changed plan first. If you disagree with a \
                         finding, ask the researcher with ask_user.",
                        findings.join("\n")
                    ),
                )
            }
        };
        let message = format!("{finished} {next}");
        self.wake_after(
            card_id,
            &finished,
            message,
            review.outcome == PlanOutcome::Failed,
        );
    }

    /// Tell a card's agent that the substeps it waited on have passed their checks.
    pub fn prerequisites_passed(&mut self, card_id: &str) {
        let finished = "The substeps this one builds on have passed their checks.";
        let message = format!(
            "{finished} Carry on with your substep now; their outputs are listed in your card."
        );
        self.wake_after(card_id, finished, message, false);
    }

    /// Wake a card's agent after something it waited for ended: a parked agent is queued
    /// to start again with `message`, a working one gets it when its turn allows, and an
    /// agent that is not running only shows `finished`.
    fn wake_after(&mut self, card_id: &str, finished: &str, message: String, error: bool) {
        let Some(live) = self.live.get_mut(card_id) else {
            return;
        };
        if self.parked.contains(card_id) && !live.running() {
            let shown = format!("{finished} Assay starts the agent again to carry on.");
            let prompt = match self.first_prompts.remove(card_id) {
                Some(FirstPrompt::Automatic {
                    message: earlier,
                    shown: earlier_shown,
                }) => FirstPrompt::Automatic {
                    message: format!("{earlier}\n\n{message}"),
                    shown: format!("{earlier_shown} {shown}"),
                },
                _ => FirstPrompt::Automatic { message, shown },
            };
            self.first_prompts.insert(card_id.to_string(), prompt);
            if !self.is_queued(card_id) {
                self.queue.push_back(card_id.to_string());
                self.queued_since
                    .entry(card_id.to_string())
                    .or_insert_with(std::time::Instant::now);
            }
            return;
        }
        if !live.running() {
            live.notice(finished, error);
            return;
        }
        let shown = ChatItem::Notice {
            text: format!("{finished} Assay told the agent."),
            error,
        };
        live.send_when_free(message, shown);
    }

    /// Feed every session's events into the chat and trace, then apply what waited for
    /// a turn to end. Returns whether files changed, and an error for the workspace.
    /// Start again, in a new conversation, every agent whose saved Claude conversation
    /// turned out not to exist. It keeps the session slot it already had.
    fn start_fresh_conversations(&mut self, ctx: &AgentContext) {
        for (agent_id, live) in &mut self.live {
            if !live.fresh_start {
                continue;
            }
            live.fresh_start = false;
            if let Err(err) = live.restart(ctx.wake()) {
                live.notice(&err, true);
                continue;
            }
            if agent_id != LEAD_ID {
                live.send_automatic(
                    KICKOFF,
                    "Assay started this task again in a new conversation.",
                );
            }
        }
    }

    pub fn pump(&mut self, ctx: &AgentContext) -> (bool, Option<String>) {
        let mut changed = false;
        for (card_id, live) in &mut self.live {
            let Some((trace_path, step)) = ctx.step_of(card_id) else {
                continue;
            };
            changed |= live.pump(ctx.root, &trace_path, &step);
        }
        changed |= self.run_lead_actions(ctx);
        self.start_fresh_conversations(ctx);
        let mut error = self.remember_limits(ctx.root);
        error = self.settle_backends(ctx).or(error);
        error = self.resume_snoozed(ctx).or(error);
        for live in self.live.values_mut() {
            live.flush_outbox();
        }
        (changed, error)
    }

    pub fn stop_all(&mut self) {
        self.live.clear();
        self.queue.clear();
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod skill_tests;
