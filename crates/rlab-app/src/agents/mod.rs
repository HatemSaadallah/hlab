//! Agent sessions for cards: starting, queueing within the session limit, the
//! researcher's commands, and feeding session events into the trace.

pub mod api_key;
pub mod lead;
pub mod live;
pub mod state;
pub mod summaries;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use rlab_core::project::Project;

use crate::Waker;
use live::{LiveSession, SessionChoice, handoff_message_with_trace};
use rlab_core::types::{AgentBackend, Billing, Effort, Model, Status};

const KICKOFF: &str = "Begin work on this card from its current step.";
const CONTINUE: &str = "Continue where you left off.";
/// Margin after the reported reset time before resuming.
const SNOOZE_MARGIN_SECS: u64 = 60;

pub use rlab_core::agent::LEAD_ID;

/// Prompt used when resuming an unfinished work card without an explicit researcher note.
/// If the card's most recent independent check failed, includes its blocking/major findings.
pub fn resume_prompt_for(root: &Path, card: &rlab_core::project::card::Card) -> String {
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
    SwitchEffort(Effort),
    /// Switch this card's session to Claude or Codex.
    SwitchBackend(AgentBackend),
    /// Continue this card (and any other paused/limit-hit sessions) on the other backend.
    ContinueWith(AgentBackend),
    UseApi {
        key: String,
        key_command: String,
    },
    Snooze,
    CancelSnooze,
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
    /// First instructions for cards whose agent is about to start.
    pub first_prompts: HashMap<String, String>,
    /// A model chosen in the panel for new sessions, overriding the project setting.
    pub panel_model: Option<Model>,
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
        match command {
            AgentCommand::Start => return self.request_start(ctx, card_id),
            AgentCommand::StartWith(prompt) => {
                if let Some(live) = self.live.get_mut(card_id)
                    && live.running()
                {
                    if live.is_idle() {
                        live.send(&prompt);
                    }
                    return None;
                }
                self.first_prompts.insert(card_id.to_string(), prompt);
                return self.request_start(ctx, card_id);
            }
            AgentCommand::Stop => {
                self.queue.retain(|queued| queued != card_id);
                self.first_prompts.remove(card_id);
                if let Some(live) = self.live.get_mut(card_id) {
                    live.stop();
                }
            }
            AgentCommand::StartSweep => return self.start_sweep_children(ctx, card_id),
            AgentCommand::ContinueWith(target) => {
                return self.continue_with_backend(ctx, card_id, target);
            }
            other => self.apply_to_session(ctx, card_id, other),
        }
        None
    }

    fn apply_to_session(&mut self, ctx: &AgentContext, card_id: &str, command: AgentCommand) {
        let step = ctx.step_of(card_id);
        let Some(live) = self.live.get_mut(card_id) else {
            return;
        };
        match command {
            AgentCommand::Interrupt => live.interrupt(),
            AgentCommand::Send(text) => live.send(&text),
            AgentCommand::Resolve { allow, answer } => {
                if let Some((trace_path, step)) = step {
                    live.resolve(allow, answer, &trace_path, &step);
                }
            }
            AgentCommand::SwitchModel(model) => {
                live.config.model = model;
                restart_and_continue(live, ctx);
            }
            AgentCommand::SwitchBackendModel(model) => {
                match live.backend() {
                    AgentBackend::Codex => {
                        live.config.codex_model = model.clone();
                        if let Some(session) = live.session_mut() {
                            let _ = session.set_model(model.as_deref().unwrap_or_default());
                        }
                        live.running_model = model;
                    }
                    AgentBackend::Agy => {
                        live.config.agy_model = model.clone();
                        if let Some(session) = live.session_mut()
                            && let Some(id) = model.as_deref().filter(|s| !s.is_empty())
                        {
                            let _ = session.set_model(id);
                            live.running_model = Some(id.to_string());
                        }
                    }
                    AgentBackend::Claude => {
                        live.config.model =
                            Model::parse(model.as_deref().unwrap_or("default"));
                        restart_and_continue(live, ctx);
                    }
                }
            }
            AgentCommand::SwitchEffort(effort) => {
                live.config.effort = effort;
                restart_and_continue(live, ctx);
            }
            AgentCommand::SwitchBackend(target) => {
                let from = live.backend();
                if from == target {
                    return;
                }
                let limit_reached = live.limit_hit || live.snooze_until.is_some();
                let step_name = step.as_ref().map(|(_, s)| s.as_str());
                let trace = ctx
                    .project
                    .and_then(|p| p.trace(card_id).ok())
                    .unwrap_or_default();
                let handoff = handoff_message_with_trace(from, card_id, step_name, limit_reached, &trace);
                if let Err(err) = live.switch_backend(target, Some(&handoff), ctx.wake()) {
                    live.notice(&err, true);
                }
            }
            AgentCommand::UseApi { key, key_command } => use_api(live, &key, &key_command, ctx),
            AgentCommand::Snooze => {
                let resets_at = live.usage.map_or(0, |usage| usage.resets_at);
                live.snooze(resets_at + SNOOZE_MARGIN_SECS);
            }
            AgentCommand::CancelSnooze => live.snooze_until = None,
            AgentCommand::Start
            | AgentCommand::StartWith(_)
            | AgentCommand::Stop
            | AgentCommand::StartSweep
            | AgentCommand::ContinueWith(_) => {}
        }
    }

    /// Model, permissions and billing for a new session. A settings file rlab cannot read
    /// stops the start: falling back to the defaults would silently ignore the
    /// researcher's choices (e.g. the permission mode).
    fn session_choice(&self, ctx: &AgentContext, card_id: &str) -> Result<SessionChoice, String> {
        let shared = rlab_core::project::settings::load(ctx.root)
            .map_err(|err| format!("Cannot start the agent: {err}"))?;
        let personal = rlab_core::project::settings::load_prefs();
        Ok(SessionChoice::from_settings(
            &shared,
            &personal,
            card_id,
            self.panel_model.clone(),
        ))
    }

    /// Switch `trigger_card` and every other paused/limit-hit session to `target` with a
    /// handoff prompt, recording the switch in the project's decision log.
    pub fn continue_with_backend(
        &mut self,
        ctx: &AgentContext,
        trigger_card: &str,
        target: AgentBackend,
    ) -> Option<String> {
        let targets: Vec<String> = self
            .live
            .iter()
            .filter(|(id, live)| {
                live.backend() != target
                    && (id.as_str() == trigger_card
                        || live.limit_hit
                        || live.snooze_until.is_some())
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut switched = 0usize;
        let mut first_error = None;
        for card_id in targets {
            let step_name = ctx.step_of(&card_id).map(|(_, s)| s);
            if let Some(live) = self.live.get_mut(&card_id) {
                let from = live.backend();
                let trace = ctx
                    .project
                    .and_then(|p| p.trace(&card_id).ok())
                    .unwrap_or_default();
                let handoff =
                    handoff_message_with_trace(from, &card_id, step_name.as_deref(), true, &trace);
                match live.switch_backend(target, Some(&handoff), ctx.wake()) {
                    Ok(()) => switched += 1,
                    Err(err) => {
                        live.notice(&err, true);
                        first_error = first_error.or(Some(err));
                    }
                }
            }
        }
        if switched > 0 {
            let from = target.other().label();
            let to = target.label();
            let what = format!(
                "Continued {switched} paused session(s) on {to} after {from} reached its usage limit"
            );
            let _ = rlab_core::project::decisions::by_researcher(ctx.root, None, &what);
        }
        first_error
    }

    fn session_limit(root: &Path) -> usize {
        rlab_core::project::settings::load(root).map_or(2, |settings| settings.max_sessions)
    }

    /// Start the card's agent now if a slot is free, otherwise queue it.
    pub fn request_start(&mut self, ctx: &AgentContext, card_id: &str) -> Option<String> {
        if self.live.get(card_id).is_some_and(LiveSession::running) || self.is_queued(card_id) {
            return None;
        }
        if card_id != LEAD_ID && self.running_count() >= Self::session_limit(ctx.root) {
            self.queue.push_back(card_id.to_string());
            return None;
        }
        self.start(ctx, card_id)
    }

    /// Start queued agents as slots free up.
    pub fn drain_queue(&mut self, ctx: &AgentContext) -> Option<String> {
        let limit = Self::session_limit(ctx.root);
        let mut error = None;
        while self.running_count() < limit {
            let Some(card_id) = self.queue.pop_front() else {
                break;
            };
            error = self.start(ctx, &card_id).or(error);
        }
        error
    }

    fn start_sweep_children(&mut self, ctx: &AgentContext, sweep_id: &str) -> Option<String> {
        let children: Vec<String> = ctx
            .project
            .map(|project| {
                project
                    .cards
                    .iter()
                    .filter(|card| {
                        card.meta.parent.as_deref() == Some(sweep_id)
                            && card.meta.status != Status::Done
                    })
                    .map(|card| card.meta.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut error = None;
        for child in children {
            if !self.live.get(&child).is_some_and(LiveSession::running) {
                error = self.request_start(ctx, &child).or(error);
            }
        }
        error
    }

    fn start(&mut self, ctx: &AgentContext, card_id: &str) -> Option<String> {
        if self.live.contains_key(card_id) {
            let prompt = self.first_prompts.remove(card_id);
            let auto_continue = (prompt.is_none() && card_id != LEAD_ID)
                .then(|| {
                    ctx.project
                        .and_then(|project| project.card(card_id))
                        .filter(|card| {
                            matches!(card.meta.status, Status::Plan | Status::Implement)
                                && !rlab_core::project::plan::is_planner(card)
                        })
                        .map(|card| resume_prompt_for(ctx.root, card))
                })
                .flatten();
            if let Some(live) = self.live.get_mut(card_id) {
                if let Err(err) = live.restart(ctx.wake()) {
                    live.notice(&err, true);
                } else if let Some(prompt) = prompt {
                    live.send(&prompt);
                } else if let Some(prompt) = auto_continue {
                    live.send_automatic(&prompt, "rlab resumed this task.");
                }
            }
            return None;
        }
        if card_id == LEAD_ID {
            return match self.session_choice(ctx, LEAD_ID) {
                Ok(choice) => self.start_lead(ctx, choice),
                Err(err) => Some(err),
            };
        }
        let project = ctx.project?;
        let card = project.card(card_id)?;
        let playbook = match project.playbook(card) {
            Ok(playbook) => playbook,
            Err(err) => return Some(err.to_string()),
        };
        let choice = match self.session_choice(ctx, card_id) {
            Ok(choice) => choice,
            Err(err) => return Some(err),
        };
        let mut live = match LiveSession::start(ctx.root, card, &playbook, choice, ctx.wake()) {
            Ok(live) => live,
            Err(err) => return Some(err),
        };
        if live.config.resume {
            match project.trace(card_id) {
                Ok(trace) => live.replay(&trace),
                Err(err) => live.notice(&format!("Could not read the trace: {err}"), true),
            }
        }
        match self.first_prompts.remove(card_id) {
            Some(prompt) if rlab_core::project::plan::is_planner(card) => live.send(&prompt),
            Some(prompt) => live.send_with_note(
                &prompt,
                "(Work on this card from its current step, following the playbook.)",
            ),
            None if !live.config.resume => live.send_automatic(KICKOFF, "rlab started this task."),
            None if matches!(card.meta.status, Status::Plan | Status::Implement)
                && !rlab_core::project::plan::is_planner(card) =>
            {
                let prompt = resume_prompt_for(ctx.root, card);
                live.send_automatic(&prompt, "rlab resumed this task.");
            }
            None => {}
        }
        self.live.insert(card_id.to_string(), live);
        None
    }

    /// Free session slots held by idle agents whose cards moved to review or finished.
    pub fn release_inactive_slots(&mut self, project: &Project) -> usize {
        let mut released = 0;
        for (card_id, live) in &mut self.live {
            if card_id == LEAD_ID || !live.is_idle() {
                continue;
            }
            let inactive = project.card(card_id).is_some_and(|card| {
                matches!(
                    card.meta.status,
                    Status::Check | Status::Done | Status::Abandoned
                )
            });
            if inactive {
                live.release_slot();
                released += 1;
            }
        }
        released
    }

    /// Tell a card's agent that one of its runs ended.
    pub fn run_finished(&mut self, card_id: &str, run: &str, code: i32) {
        let Some(live) = self.live.get_mut(card_id) else {
            return;
        };
        if !live.running() {
            live.notice(
                &format!("Run {run} finished with exit code {code}."),
                code != 0,
            );
            return;
        }
        live.send(&format!(
            "Run {run} finished with exit code {code}. Read its log (`rlab logs {card_id} {run}`) and \
             metrics (`rlab metrics summary {card_id} {run}`), then continue with the current step."
        ));
    }

    /// Feed every session's events into the chat and trace. Returns true if files changed.
    pub fn pump(&mut self, ctx: &AgentContext) -> bool {
        let mut changed = false;
        for (card_id, live) in &mut self.live {
            let Some((trace_path, step)) = ctx.step_of(card_id) else {
                continue;
            };
            changed |= live.pump(ctx.root, &trace_path, &step);
            live.tick(ctx.wake());
        }
        changed |= self.run_lead_actions(ctx);
        changed
    }

    pub fn stop_all(&mut self) {
        self.live.clear();
        self.queue.clear();
    }
}

fn restart_and_continue(live: &mut LiveSession, ctx: &AgentContext) {
    let was_blocked = live.limit_hit;
    match live.restart(ctx.wake()) {
        Ok(()) if was_blocked => live.send(CONTINUE),
        Ok(()) => {}
        Err(err) => live.notice(&err, true),
    }
}

fn use_api(live: &mut LiveSession, key: &str, key_command: &str, ctx: &AgentContext) {
    let helper = if key_command.is_empty() {
        match api_key::save(key) {
            Ok(helper) => helper,
            Err(err) => {
                live.notice(&format!("Could not save the API key: {err}"), true);
                return;
            }
        }
    } else {
        key_command.to_string()
    };
    live.config.backend = Billing::Api {
        key_command: helper,
    };
    live.notice("Switched this session to API billing.", false);
    restart_and_continue(live, ctx);
}
