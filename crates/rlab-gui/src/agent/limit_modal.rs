//! The dialog shown over the studio when Claude's usage limit is reached: snooze until
//! it resets, switch to another model, or switch the session to an API key.

use egui::{RichText, Ui};

use crate::agent::actions as agent_actions;
use crate::agent::live::unix_now;
use crate::agent::panel::{Action, MODELS};
use crate::state::Studio;
use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;

/// Show the dialog for the first card whose agent hit the limit and has not been
/// snoozed or dismissed.
pub fn show(studio: &mut Studio, ctx: &egui::Context) {
    let blocked = studio
        .live
        .iter()
        .find(|(_, live)| live.limit_hit && live.snooze_until.is_none() && !live.limit_dismissed)
        .map(|(card, live)| (card.clone(), live.usage.map_or(0, |usage| usage.resets_at)));
    let Some((card_id, resets_at)) = blocked else {
        return;
    };
    let mut open = true;
    let mut action = None;
    egui::Window::new(format!("{}  Claude usage limit reached", icons::WARNING))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(560.0)
        .show(ctx, |ui| {
            ui.label(kit::muted(format!("The agent on {card_id} has stopped.")));
            if resets_at > 0 {
                let left = resets_at.saturating_sub(unix_now());
                ui.label(
                    RichText::new(format!(
                        "Your limit resets at {} (in {}h {:02}m).",
                        crate::ui::theme::clock(resets_at * 1000),
                        left / 3600,
                        (left % 3600) / 60
                    ))
                    .font(theme::medium(13.5)),
                );
            }
            ui.add_space(10.0);
            action = choices(ui, studio, resets_at > 0);
        });
    if let Some(action) = action {
        agent_actions::apply(studio, &card_id, action, ctx);
    }
    if !open && let Some(live) = studio.live.get_mut(&card_id) {
        live.limit_dismissed = true;
    }
}

fn choices(ui: &mut Ui, studio: &mut Studio, can_snooze: bool) -> Option<Action> {
    let mut action = None;
    option_card(
        ui,
        icons::PAUSE,
        "Snooze until it resets",
        "The session waits and resumes by itself, on the same conversation.",
        |ui| {
            if ui
                .add_enabled_ui(can_snooze, |ui| {
                    kit::primary_button(ui, icons::TIMER, "Snooze")
                })
                .inner
                .clicked()
            {
                action = Some(Action::Snooze);
            }
        },
    );
    option_card(
        ui,
        icons::SHUFFLE,
        "Switch model",
        "Continue now on another model, if it still has room in your plan.",
        |ui| {
            ui.horizontal(|ui| {
                let model = &mut studio.agent.model;
                if model.is_empty() {
                    *model = MODELS[0].to_string();
                }
                egui::ComboBox::from_id_salt("limit-modal-model")
                    .selected_text(model.as_str())
                    .show_ui(ui, |ui| {
                        for choice in MODELS {
                            ui.selectable_value(model, choice.to_string(), choice);
                        }
                    });
                if kit::button(ui, icons::ARROW_RIGHT, "Switch and continue").clicked() {
                    action = Some(Action::SwitchModel(studio.agent.model.clone()));
                }
            });
        },
    );
    option_card(
        ui,
        icons::KEY,
        "Switch to API mode",
        "Continue now on an Anthropic API key, billed per token.",
        |ui| {
            let saved = crate::agent::api_key::saved_helper();
            ui.horizontal(|ui| {
                if let Some(helper) = &saved
                    && kit::button(ui, icons::KEY, "Use saved key").clicked()
                {
                    action = Some(Action::UseApi {
                        key: String::new(),
                        key_command: helper.clone(),
                    });
                }
                ui.add(
                    egui::TextEdit::singleline(&mut studio.agent.api_key)
                        .password(true)
                        .hint_text("or paste sk-ant-…")
                        .desired_width(200.0),
                );
                let ready = !studio.agent.api_key.trim().is_empty();
                if ui
                    .add_enabled_ui(ready, |ui| {
                        kit::button(ui, icons::ARROW_RIGHT, "Use this key")
                    })
                    .inner
                    .clicked()
                {
                    action = Some(Action::UseApi {
                        key: std::mem::take(&mut studio.agent.api_key),
                        key_command: String::new(),
                    });
                }
            });
        },
    );
    action
}

fn option_card(ui: &mut Ui, icon: &str, title: &str, detail: &str, body: impl FnOnce(&mut Ui)) {
    kit::card(false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::icon_chip(ui, icon, theme::ACCENT, 28.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(title).font(theme::semibold(14.0)));
                ui.label(kit::muted(detail).size(12.0));
            });
        });
        ui.add_space(6.0);
        body(ui);
    });
    ui.add_space(6.0);
}
