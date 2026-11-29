//! The researcher's commands for one live session: messages, answers, interrupts, model
//! and effort changes, and snoozes. Changes that need a restart only touch the config of
//! a stopped session, and wait for the turn to end on a busy one.

use rlab_core::types::{AgentBackend, Effort, Model};

use super::live::ChatItem;
use super::live::{Deferred, LiveSession};
use super::{
    AgentCommand, AgentContext, Agents, CONTINUE, CONTINUE_ON_NEW_MODEL, SNOOZE_MARGIN_SECS,
};

impl Agents {
    pub(super) fn apply_to_session(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        command: AgentCommand,
    ) {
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
            AgentCommand::SwitchModel(model) => switch_claude_model(live, model, ctx),
            AgentCommand::SwitchBackendModel(model) => switch_backend_model(live, model, ctx),
            AgentCommand::SwitchModelNow(model) => switch_claude_model_now(live, model, ctx),
            AgentCommand::SwitchBackendModelNow(model) => {
                switch_backend_model_now(live, model, ctx)
            }
            AgentCommand::SwitchEffort(effort) => switch_effort(live, effort, ctx),
            AgentCommand::Snooze => {
                let resets_at = live.usage.map_or(0, |usage| usage.resets_at);
                live.snooze(resets_at + SNOOZE_MARGIN_SECS);
            }
            AgentCommand::CancelSnooze => live.snooze_until = None,
            AgentCommand::Start
            | AgentCommand::StartWith(_)
            | AgentCommand::StartAutomatic { .. }
            | AgentCommand::Continue
            | AgentCommand::Stop
            | AgentCommand::StartSweep
            | AgentCommand::SwitchBackend(_)
            | AgentCommand::ContinueWith(_)
            | AgentCommand::EndFallback => {}
        }
    }
}

const NEXT_TURN: &str = "The new model applies from the agent's next turn.";

fn switch_effort(live: &mut LiveSession, effort: Effort, ctx: &AgentContext) {
    live.config.effort = effort;
    if live.backend() == AgentBackend::Agy {
        live.notice("AGY has no effort setting; nothing changes for it.", false);
        return;
    }
    restart_when_free(live, ctx);
}

fn switch_claude_model(live: &mut LiveSession, model: Model, ctx: &AgentContext) {
    if live.running() {
        live.requested_model = Some(model.as_str().to_string());
    }
    live.config.model = model;
    restart_when_free(live, ctx);
}

/// Codex and AGY change model mid-session, from the next turn on; Claude restarts.
fn switch_backend_model(live: &mut LiveSession, model: Option<String>, ctx: &AgentContext) {
    let model = model.filter(|model| !model.trim().is_empty());
    match live.backend() {
        AgentBackend::Claude => {
            let parsed = Model::parse(model.as_deref().unwrap_or_default());
            switch_claude_model(live, parsed, ctx);
        }
        AgentBackend::Codex => {
            live.config.codex_model = model.clone();
            set_live_model(live, model.as_deref().unwrap_or_default(), NEXT_TURN);
        }
        AgentBackend::Agy => {
            live.config.agy_model = model.clone();
            match model {
                Some(id) => set_live_model(live, &id, NEXT_TURN),
                // AGY cannot go back to its default mid-session; a restart picks it up.
                None => restart_when_free(live, ctx),
            }
        }
    }
}

/// Claude changes model mid-turn (a `set_model` control request applies from its next
/// step), so nothing restarts. The default model has no name to ask for, and a stopped
/// session only needs its config: both take the usual path.
fn switch_claude_model_now(live: &mut LiveSession, model: Model, ctx: &AgentContext) {
    if !live.running() || live.backend() != AgentBackend::Claude || model == Model::Default {
        switch_claude_model(live, model, ctx);
        return;
    }
    live.config.model = model.clone();
    set_live_model(
        live,
        model.as_str(),
        "Claude uses the new model from its next step.",
    );
}

/// Codex and AGY take a new model only from their next turn: a working agent's turn is
/// stopped, the model set, and the agent told to carry on.
fn switch_backend_model_now(live: &mut LiveSession, model: Option<String>, ctx: &AgentContext) {
    let model = model.filter(|model| !model.trim().is_empty());
    let busy = live.busy_since.is_some();
    match live.backend() {
        AgentBackend::Claude => {
            let parsed = Model::parse(model.as_deref().unwrap_or_default());
            switch_claude_model_now(live, parsed, ctx);
            return;
        }
        AgentBackend::Codex => live.config.codex_model = model.clone(),
        AgentBackend::Agy => live.config.agy_model = model.clone(),
    }
    if !busy || (live.backend() == AgentBackend::Agy && model.is_none()) {
        switch_backend_model(live, model, ctx);
        return;
    }
    live.interrupt();
    let Some(session) = live.session_mut() else {
        return;
    };
    if let Err(err) = session.set_model(model.as_deref().unwrap_or_default()) {
        live.notice(&format!("Could not switch the model: {err}"), true);
        return;
    }
    // No requested model to confirm: the interrupted turn ends with an error that would
    // read as the backend refusing the switch.
    live.running_model = model.clone();
    live.send_when_free(
        CONTINUE_ON_NEW_MODEL.to_string(),
        ChatItem::Notice {
            text: "You switched the model while the agent worked; it carries on from where it stopped.".to_string(),
            error: false,
        },
    );
}

/// Ask the running session for `model` (blank: the default); the chat and footer show
/// "switching…" until a turn confirms it.
fn set_live_model(live: &mut LiveSession, model: &str, applies: &str) {
    let Some(session) = live.session_mut() else {
        live.notice("The new model applies from the next start.", false);
        return;
    };
    match session.set_model(model) {
        Ok(()) => {
            live.requested_model = Some(model.to_string());
            live.notice(applies, false);
        }
        Err(err) => live.notice(&format!("Could not switch the model: {err}"), true),
    }
}

/// Restart a running session to apply new settings, waiting for its turn to end. A
/// stopped session only keeps the new settings for its next start.
fn restart_when_free(live: &mut LiveSession, ctx: &AgentContext) {
    if !live.running() {
        live.notice("The change applies from the next start.", false);
        return;
    }
    if !live.between_turns() {
        live.defer(Deferred::Restart);
        return;
    }
    restart_now(live, ctx);
}

/// Restart between turns; a session stopped by its limit is asked to continue.
pub(super) fn restart_now(live: &mut LiveSession, ctx: &AgentContext) {
    let was_blocked = live.limit_hit;
    match live.restart(ctx.wake()) {
        Ok(()) if was_blocked => {
            live.send_automatic(CONTINUE, "Assay asked the agent to continue.")
        }
        Ok(()) => {}
        Err(err) => live.notice(&err, true),
    }
}
