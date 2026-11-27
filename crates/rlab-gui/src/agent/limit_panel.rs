//! Plan usage meters, and the choices shown when the usage limit runs out.

use egui::{RichText, Ui};
use rlab_core::agent::Usage;

use crate::agent::live::{LiveSession, unix_now};
use crate::agent::panel::{Action, AgentSettings, model_picker};
use crate::ui::theme;

pub fn usage_meters(ui: &mut Ui, usage: &Usage) {
    ui.horizontal(|ui| {
        meter(ui, "5h", usage.five_hour);
        meter(ui, "7d", usage.seven_day);
        if usage.resets_at > 0 {
            let when = theme::clock(usage.resets_at * 1000);
            ui.label(
                RichText::new(format!("resets {when}"))
                    .small()
                    .color(theme::TEXT_DIM),
            );
        }
    });
}

pub fn meter(ui: &mut Ui, label: &str, fraction: Option<f64>) {
    let Some(fraction) = fraction else {
        return;
    };
    let color = match fraction {
        f if f >= 0.95 => theme::RED,
        f if f >= 0.75 => theme::ORANGE,
        _ => theme::GREEN,
    };
    ui.label(RichText::new(label).small());
    ui.add(
        egui::ProgressBar::new(fraction as f32)
            .desired_width(70.0)
            .fill(color)
            .text(format!("{:.0}%", fraction * 100.0)),
    );
}

pub fn limit_banner(
    ui: &mut Ui,
    live: &mut LiveSession,
    settings: &mut AgentSettings,
) -> Option<Action> {
    let resets_at = live.usage.map_or(0, |usage| usage.resets_at);
    let mut action = None;
    egui::Frame::new()
        .fill(theme::ORANGE.gamma_multiply(0.18))
        .stroke(egui::Stroke::new(1.0, theme::ORANGE))
        .corner_radius(6)
        .inner_margin(8.0)
        .show(ui, |ui| {
            if let Some(until) = live.snooze_until {
                ui.label(format!(
                    "Snoozed. The session resumes by itself in {}.",
                    countdown(until)
                ));
                if ui.button("Cancel snooze").clicked() {
                    action = Some(Action::CancelSnooze);
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(1));
                return;
            }
            let reset = if resets_at > 0 {
                format!(
                    " It resets at {} (in {}).",
                    theme::clock(resets_at * 1000),
                    countdown(resets_at)
                )
            } else {
                String::new()
            };
            ui.label(RichText::new(format!("Your Claude usage limit is reached.{reset}")).strong());
            ui.label("Choose how to continue:");
            action = limit_choices(ui, settings, resets_at > 0);
        });
    action
}

pub fn limit_choices(
    ui: &mut Ui,
    settings: &mut AgentSettings,
    can_snooze: bool,
) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        model_picker(ui, &mut settings.model, "limit-model");
        if ui.button("Switch model").clicked() {
            action = Some(Action::SwitchModel(settings.model.clone()));
        }
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut settings.api_key)
                .password(true)
                .hint_text("sk-ant-… API key")
                .desired_width(180.0),
        );
        ui.label("or");
        ui.add(
            egui::TextEdit::singleline(&mut settings.key_command)
                .hint_text("command that prints the key")
                .desired_width(160.0),
        );
    });
    let has_key = !settings.api_key.trim().is_empty() || !settings.key_command.trim().is_empty();
    ui.horizontal(|ui| {
        if let Some(saved) = crate::agent::api_key::saved_helper()
            && ui.button("Use saved API key (billed)").clicked()
        {
            action = Some(Action::UseApi {
                key: String::new(),
                key_command: saved,
            });
        }
        let api = ui.add_enabled(has_key, egui::Button::new("Use API key (billed)"));
        if api.clicked() {
            action = Some(Action::UseApi {
                key: std::mem::take(&mut settings.api_key),
                key_command: settings.key_command.trim().to_string(),
            });
        }
        if ui
            .add_enabled(can_snooze, egui::Button::new("Snooze until reset"))
            .clicked()
        {
            action = Some(Action::Snooze);
        }
    });
    action
}

pub fn countdown(until: u64) -> String {
    let left = until.saturating_sub(unix_now());
    format!("{}h {:02}m", left / 3600, (left % 3600) / 60)
}
