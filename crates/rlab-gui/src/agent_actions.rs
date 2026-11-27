//! Carrying out what the researcher chose in the agent panel.

use rlab_core::agent::Backend;

use crate::agent_panel::{Action, MODELS};
use crate::api_key;
use crate::live::{LiveSession, SessionChoice};
use crate::state::Studio;

const KICKOFF: &str = "Begin work on this card from its current step.";
const CONTINUE: &str = "Continue where you left off.";
/// Margin after the reported reset time before resuming.
const SNOOZE_MARGIN_SECS: u64 = 60;

fn waker(ctx: &egui::Context) -> impl Fn() + Send + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

fn model_choice(choice: &str) -> Option<String> {
    (choice != MODELS[0] && !choice.is_empty()).then(|| choice.to_string())
}

pub fn apply(studio: &mut Studio, card_id: &str, action: Action, ctx: &egui::Context) {
    if let Action::Start = action {
        request_start(studio, card_id, ctx);
        return;
    }
    if let Action::StartWith(prompt) = action {
        studio.first_prompts.insert(card_id.to_string(), prompt);
        request_start(studio, card_id, ctx);
        return;
    }
    if let Action::StartSweep = action {
        start_sweep_children(studio, card_id, ctx);
        return;
    }
    let step = studio
        .project
        .as_ref()
        .and_then(|project| project.card(card_id))
        .map(|card| card.meta.step.clone())
        .unwrap_or_default();
    let trace_path = studio
        .project
        .as_ref()
        .map(|project| project.trace_path(card_id));
    let Some(live) = studio.live.get_mut(card_id) else {
        return;
    };
    match action {
        Action::Start | Action::StartWith(_) | Action::StartSweep => {}
        Action::Stop => live.stop(),
        Action::Interrupt => live.interrupt(),
        Action::Send(text) => live.send(&text),
        Action::Resolve { allow, answer } => {
            if let Some(trace_path) = trace_path {
                live.resolve(allow, answer, &trace_path, &step);
            }
        }
        Action::SwitchModel(model) => {
            live.config.model = model_choice(&model);
            restart_and_continue(live, ctx);
        }
        Action::SwitchEffort(effort) => {
            live.config.effort = (effort != "default").then_some(effort);
            restart_and_continue(live, ctx);
        }
        Action::UseApi { key, key_command } => use_api(live, &key, &key_command, ctx),
        Action::Snooze => {
            let resets_at = live.usage.map_or(0, |usage| usage.resets_at);
            live.snooze(resets_at + SNOOZE_MARGIN_SECS);
        }
        Action::CancelSnooze => live.snooze_until = None,
    }
}

/// Start an agent for the card now if a slot is free, otherwise queue it.
pub fn request_start(studio: &mut Studio, card_id: &str, ctx: &egui::Context) {
    let limit = rlab_core::settings::load(&studio.root).map_or(2, |settings| settings.max_sessions);
    let running = studio.live.values().filter(|live| live.running()).count();
    if running >= limit {
        if !studio.start_queue.iter().any(|queued| queued == card_id) {
            studio.start_queue.push_back(card_id.to_string());
        }
        return;
    }
    start(studio, card_id, ctx);
}

/// Start queued agents as slots free up.
pub fn drain_queue(studio: &mut Studio, ctx: &egui::Context) {
    let limit = rlab_core::settings::load(&studio.root).map_or(2, |settings| settings.max_sessions);
    while studio.live.values().filter(|live| live.running()).count() < limit {
        let Some(card_id) = studio.start_queue.pop_front() else {
            return;
        };
        start(studio, &card_id, ctx);
    }
}

/// Queue an agent for every child of a sweep that is not done and has no agent.
pub fn start_sweep_children(studio: &mut Studio, sweep_id: &str, ctx: &egui::Context) {
    let children: Vec<String> = studio
        .project
        .as_ref()
        .map(|project| {
            project
                .cards
                .iter()
                .filter(|card| card.meta.parent.as_deref() == Some(sweep_id))
                .filter(|card| card.meta.status != rlab_core::card::Status::Done)
                .map(|card| card.meta.id.clone())
                .collect()
        })
        .unwrap_or_default();
    for child in children {
        let running = studio.live.get(&child).is_some_and(LiveSession::running);
        if !running {
            request_start(studio, &child, ctx);
        }
    }
}

/// Tell a card's agent that one of its runs ended.
pub fn run_finished(studio: &mut Studio, card_id: &str, run: &str, code: i32) {
    let Some(live) = studio.live.get_mut(card_id) else {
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

fn start(studio: &mut Studio, card_id: &str, ctx: &egui::Context) {
    if let Some(live) = studio.live.get_mut(card_id) {
        if let Err(err) = live.restart(waker(ctx)) {
            live.notice(&err, true);
        }
        return;
    }
    let Some(project) = &studio.project else {
        return;
    };
    let Some(card) = project.card(card_id) else {
        return;
    };
    let playbook = match project.playbook(card) {
        Ok(playbook) => playbook,
        Err(err) => {
            studio.error = Some(err.to_string());
            return;
        }
    };
    let prefs = rlab_core::settings::load_prefs();
    let project_model = rlab_core::settings::load(&studio.root)
        .map(|settings| settings.model)
        .unwrap_or_default();
    let panel_model = if studio.agent.model.is_empty() || studio.agent.model == "default" {
        project_model
    } else {
        studio.agent.model.clone()
    };
    let choice = SessionChoice::from_prefs(&prefs, Some(&panel_model));
    match LiveSession::start(&studio.root, card, &playbook, choice, waker(ctx)) {
        Ok(mut live) => {
            if live.config.resume {
                match project.trace(card_id) {
                    Ok(trace) => live.replay(&trace),
                    Err(err) => live.notice(&format!("Could not read the trace: {err}"), true),
                }
            }
            match studio.first_prompts.remove(card_id) {
                Some(prompt) => live.send(&format!(
                    "{prompt}\n\n(Work on this card from its current step, following the playbook.)"
                )),
                None if !live.config.resume => live.send(KICKOFF),
                None => {}
            }
            studio.live.insert(card_id.to_string(), live);
        }
        Err(err) => studio.error = Some(err),
    }
}

fn restart_and_continue(live: &mut LiveSession, ctx: &egui::Context) {
    let was_blocked = live.limit_hit;
    match live.restart(waker(ctx)) {
        Ok(()) if was_blocked => live.send(CONTINUE),
        Ok(()) => {}
        Err(err) => live.notice(&err, true),
    }
}

fn use_api(live: &mut LiveSession, key: &str, key_command: &str, ctx: &egui::Context) {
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
    live.config.backend = Backend::Api {
        key_command: helper,
    };
    live.notice("Switched this session to API billing.", false);
    restart_and_continue(live, ctx);
}

/// Feed every live session's events into the studio. Returns true if files changed.
pub fn pump_all(studio: &mut Studio, ctx: &egui::Context) -> bool {
    let Some(project) = &studio.project else {
        return false;
    };
    let targets: Vec<(String, std::path::PathBuf, String)> = studio
        .live
        .keys()
        .filter_map(|card_id| {
            let card = project.card(card_id)?;
            Some((
                card_id.clone(),
                project.trace_path(card_id),
                card.meta.step.clone(),
            ))
        })
        .collect();
    let mut reload = false;
    for (card_id, trace_path, step) in targets {
        let Some(live) = studio.live.get_mut(&card_id) else {
            continue;
        };
        reload |= live.pump(&studio.root, &trace_path, &step);
        live.tick(waker(ctx));
    }
    reload
}
