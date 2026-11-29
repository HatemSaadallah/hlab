//! Starting agents within the session limit (`[agents] max_sessions`): queueing,
//! starting or restarting on the backend each agent should run on now, and the first
//! message it gets (the researcher's, a handoff, the kickoff or a resume prompt).

use std::path::Path;

use rlab_core::project::card::Card;
use rlab_core::types::{AgentBackend, Status};

use super::live::{ChatItem, LiveSession, SessionChoice, SwitchReason};
use super::{
    AgentContext, Agents, FirstPrompt, KICKOFF, LEAD_ID, RESUME_AFTER_LIMIT, resume_prompt_for,
};

impl Agents {
    /// Model, permissions and billing for a new session, on the backend the card is
    /// configured for (or the fallback for it). A settings file Assay cannot read stops
    /// the start: falling back to the defaults would silently ignore the researcher's
    /// choices (e.g. the permission mode).
    pub(super) fn session_choice(
        &self,
        ctx: &AgentContext,
        card_id: &str,
    ) -> Result<SessionChoice, String> {
        let shared = rlab_core::project::settings::load(ctx.root)
            .map_err(|err| format!("Cannot start the agent: {err}"))?;
        let personal = rlab_core::project::settings::load_prefs();
        let mut choice =
            SessionChoice::from_settings(&shared, &personal, card_id, self.panel_model.clone());
        choice.agent_backend = self.backend_to_start(choice.agent_backend);
        choice.binaries = self.binaries.clone();
        Ok(choice)
    }

    fn session_limit(root: &Path) -> Result<usize, String> {
        rlab_core::project::settings::load(root)
            .map(|settings| settings.max_sessions)
            .map_err(|err| format!("Cannot read the session limit: {err}"))
    }

    /// Start the card's agent now if a slot is free, otherwise queue it.
    pub fn request_start(&mut self, ctx: &AgentContext, card_id: &str) -> Option<String> {
        if self.live.get(card_id).is_some_and(LiveSession::running) || self.is_queued(card_id) {
            return None;
        }
        if card_id != LEAD_ID {
            let limit = match Self::session_limit(ctx.root) {
                Ok(limit) => limit,
                Err(err) => return Some(err),
            };
            if self.running_count() >= limit {
                self.queue.push_back(card_id.to_string());
                self.queued_since
                    .entry(card_id.to_string())
                    .or_insert_with(std::time::Instant::now);
                return None;
            }
        }
        self.start(ctx, card_id)
    }

    /// Start queued agents as slots free up.
    pub fn drain_queue(&mut self, ctx: &AgentContext) -> Option<String> {
        if self.queue.is_empty() {
            return None;
        }
        let limit = match Self::session_limit(ctx.root) {
            Ok(limit) => limit,
            Err(err) => return Some(err),
        };
        let mut error = None;
        while self.running_count() < limit {
            let Some(card_id) = self.queue.pop_front() else {
                break;
            };
            error = self.start(ctx, &card_id).or(error);
        }
        error
    }

    pub(super) fn start_sweep_children(
        &mut self,
        ctx: &AgentContext,
        sweep_id: &str,
    ) -> Option<String> {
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

    pub(super) fn start(&mut self, ctx: &AgentContext, card_id: &str) -> Option<String> {
        self.parked.remove(card_id);
        self.queued_since.remove(card_id);
        let choice = match self.session_choice(ctx, card_id) {
            Ok(choice) => choice,
            Err(err) => return Some(err),
        };
        if self.live.contains_key(card_id) {
            return self.restart_existing(ctx, card_id, choice.agent_backend);
        }
        if card_id == LEAD_ID {
            return self.start_lead(ctx, choice);
        }
        let project = ctx.project?;
        let card = project.card(card_id)?;
        let playbook = match project.playbook(card) {
            Ok(playbook) => playbook,
            Err(err) => return Some(err.to_string()),
        };
        let mut live = match LiveSession::start(ctx.root, card, &playbook, choice, ctx.wake()) {
            Ok(live) => live,
            Err(err) => return Some(err),
        };
        match project.trace(card_id) {
            Ok(trace) => live.replay(&trace),
            Err(err) => live.notice(&format!("Could not read the trace: {err}"), true),
        }
        let handed_off = self.hand_over_if_moved(ctx, card_id, &mut live);
        let prompt = self.first_prompts.remove(card_id);
        deliver_first_prompt(ctx.root, &mut live, card, prompt, handed_off);
        self.live.insert(card_id.to_string(), live);
        None
    }

    /// Start an agent whose session is stopped (or snoozed) again, on the backend it
    /// should run on now, handing the work over when that backend changed.
    fn restart_existing(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        desired: AgentBackend,
    ) -> Option<String> {
        let from = self.live.get(card_id)?.backend();
        let prompt = self.first_prompts.remove(card_id);
        let handoff = (from != desired)
            .then(|| self.handoff_text(ctx, card_id, from, &SwitchReason::Configured));
        let card = ctx.project.and_then(|project| project.card(card_id));
        let live = self.live.get_mut(card_id)?;
        let started = match &handoff {
            Some(text) => live.switch_backend(desired, text, ctx.wake()),
            None => live.restart(ctx.wake()),
        };
        if let Err(err) = started {
            live.notice(&err, true);
            return None;
        }
        match card {
            Some(card) => deliver_first_prompt(ctx.root, live, card, prompt, handoff.is_some()),
            None => deliver_prompt(live, prompt),
        }
        if handoff.is_some() {
            return self.record_move(ctx, card_id, from, desired, &SwitchReason::Configured);
        }
        None
    }

    /// Start snoozed agents whose usage limit has reset, within the session limit.
    pub(super) fn resume_snoozed(&mut self, ctx: &AgentContext) -> Option<String> {
        let due: Vec<String> = self
            .live
            .iter()
            .filter(|(_, live)| live.snooze_over())
            .map(|(id, _)| id.clone())
            .collect();
        let mut error = None;
        for card_id in due {
            if let Some(live) = self.live.get_mut(&card_id) {
                live.snooze_until = None;
            }
            let prompt = FirstPrompt::Automatic {
                message: RESUME_AFTER_LIMIT.to_string(),
                shown: "The usage limit has reset; Assay resumed this task.".to_string(),
            };
            self.first_prompts.insert(card_id.clone(), prompt);
            error = self.request_start(ctx, &card_id).or(error);
        }
        error
    }
}

/// The first message a freshly started agent gets: the queued prompt, else a handoff
/// already went out, else the kickoff for new work or a resume prompt for unfinished work.
fn deliver_first_prompt(
    root: &Path,
    live: &mut LiveSession,
    card: &Card,
    prompt: Option<FirstPrompt>,
    handed_off: bool,
) {
    let planner = rlab_core::project::plan::is_planner(card);
    match prompt {
        Some(FirstPrompt::Researcher(text)) if !planner => {
            let note = "(Work on this card from its current step, following the playbook.)";
            let message = format!("{text}\n\n{note}");
            live.send_when_free(message, ChatItem::User(text));
        }
        Some(prompt) => deliver_prompt(live, Some(prompt)),
        None if handed_off => {}
        None if !live.config.resume => live.send_automatic(KICKOFF, "Assay started this task."),
        None if matches!(card.meta.status, Status::Plan | Status::Implement) && !planner => {
            let text = resume_prompt_for(root, card);
            live.send_automatic(&text, "Assay resumed this task.");
        }
        None => {}
    }
}

pub(super) fn deliver_prompt(live: &mut LiveSession, prompt: Option<FirstPrompt>) {
    match prompt {
        Some(FirstPrompt::Researcher(text)) => {
            live.send_when_free(text.clone(), ChatItem::User(text))
        }
        Some(FirstPrompt::Automatic { message, shown }) => {
            let item = ChatItem::Notice {
                text: shown,
                error: false,
            };
            live.send_when_free(message, item);
        }
        None => {}
    }
}
