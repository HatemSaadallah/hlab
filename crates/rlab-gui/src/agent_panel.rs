//! The agent panel: talk to the card's agent, answer its questions and permission
//! requests, watch plan usage, and decide what to do when the limit runs out.

use egui::{Color32, RichText, Ui};
use rlab_core::agent::{Backend, Usage};

use crate::live::{ASK_TOOL, ChatItem, LiveSession, unix_now};
use crate::theme;

pub const MODELS: [&str; 4] = ["default", "opus", "sonnet", "haiku"];

/// Choices for new sessions, and the API key form.
#[derive(Default)]
pub struct AgentSettings {
    pub model: String,
    pub api_key: String,
    pub key_command: String,
}

pub enum Action {
    Start,
    Stop,
    Interrupt,
    Send(String),
    Resolve { allow: bool, answer: Option<String> },
    SwitchModel(String),
    UseApi { key: String, key_command: String },
    Snooze,
    CancelSnooze,
}

pub fn show(
    ui: &mut Ui,
    live: Option<&mut LiveSession>,
    settings: &mut AgentSettings,
) -> Option<Action> {
    let Some(live) = live else {
        return not_started(ui, settings);
    };
    let mut action = header(ui, live);
    if let Some(usage) = live.usage {
        usage_meters(ui, &usage);
    }
    if live.limit_hit || live.snooze_until.is_some() {
        action = action.or(limit_banner(ui, live, settings));
    }
    ui.separator();
    // The compose area is pinned to the bottom; the chat fills what is left above it.
    let compose = egui::Panel::bottom("agent-compose")
        .resizable(false)
        .show(ui, |ui| {
            let answered = if live.pending.is_empty() {
                None
            } else {
                pending_request(ui, live)
            };
            answered.or(input(ui, live))
        })
        .inner;
    egui::ScrollArea::vertical()
        .id_salt("chat")
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for item in &live.chat {
                chat_item(ui, item);
            }
            if live.busy {
                ui.add(egui::Spinner::new());
            }
        });
    action.or(compose)
}

fn not_started(ui: &mut Ui, settings: &mut AgentSettings) -> Option<Action> {
    ui.label("No agent is attached to this card.");
    model_picker(ui, &mut settings.model, "new-model");
    let label = RichText::new("▶ Start agent").strong();
    ui.button(label)
        .on_hover_text("Starts Claude Code on your subscription and resumes this card's session if it has one.")
        .clicked()
        .then_some(Action::Start)
}

fn model_picker(ui: &mut Ui, model: &mut String, id: &str) {
    if model.is_empty() {
        *model = MODELS[0].to_string();
    }
    egui::ComboBox::from_id_salt(id)
        .selected_text(format!("model: {model}"))
        .show_ui(ui, |ui| {
            for choice in MODELS {
                ui.selectable_value(model, choice.to_string(), choice);
            }
        });
}

fn header(ui: &mut Ui, live: &mut LiveSession) -> Option<Action> {
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        let (state, color) = match (live.running(), !live.pending.is_empty(), live.busy) {
            (false, _, _) => ("stopped", theme::GREY),
            (true, true, _) => ("needs you", theme::ORANGE),
            (true, false, true) => ("working", theme::BLUE),
            (true, false, false) => ("idle", theme::GREEN),
        };
        ui.label(RichText::new("⏺").color(color));
        ui.label(RichText::new(state).color(color).strong());
        backend_badge(ui, &live.config.backend);
        let current = live.config.model.clone().unwrap_or_else(|| MODELS[0].to_string());
        let mut chosen = current.clone();
        model_picker(ui, &mut chosen, "live-model");
        if chosen != current {
            action = Some(Action::SwitchModel(chosen));
        }
        if live.running() {
            if live.busy && ui.button("⏹ Interrupt").clicked() {
                action = Some(Action::Interrupt);
            }
            if ui.button("Stop").clicked() {
                action = Some(Action::Stop);
            }
        } else if ui.button("▶ Start").clicked() {
            action = Some(Action::Start);
        }
        if live.cost_usd > 0.0 {
            let tip = "What these turns would cost at API prices. On a subscription you are not charged this.";
            ui.label(RichText::new(format!("≈ ${:.2}", live.cost_usd)).small().color(theme::TEXT_DIM))
                .on_hover_text(tip);
        }
    });
    action
}

fn backend_badge(ui: &mut Ui, backend: &Backend) {
    let (text, color) = match backend {
        Backend::Subscription => ("subscription", theme::TEAL),
        Backend::Api { .. } => ("API billing", theme::RED),
    };
    ui.label(
        RichText::new(text)
            .small()
            .color(Color32::BLACK)
            .background_color(color),
    );
}

fn usage_meters(ui: &mut Ui, usage: &Usage) {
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

fn meter(ui: &mut Ui, label: &str, fraction: Option<f64>) {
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

fn limit_banner(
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

fn limit_choices(ui: &mut Ui, settings: &mut AgentSettings, can_snooze: bool) -> Option<Action> {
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
        if let Some(saved) = crate::api_key::saved_helper()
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

fn countdown(until: u64) -> String {
    let left = until.saturating_sub(unix_now());
    format!("{}h {:02}m", left / 3600, (left % 3600) / 60)
}

fn chat_item(ui: &mut Ui, item: &ChatItem) {
    match item {
        ChatItem::User(text) => bubble(ui, "You", text, theme::BLUE),
        ChatItem::Agent(text) => bubble(ui, "Agent", text, theme::GREEN),
        ChatItem::Tool {
            name,
            summary,
            result,
            ..
        } => tool_card(ui, name, summary, result.as_ref()),
        ChatItem::Question { text, answer } => {
            bubble(
                ui,
                "Question",
                &format!("{text}\nYour answer: {answer}"),
                theme::ORANGE,
            );
        }
        ChatItem::Notice { text, error } => {
            let color = if *error { theme::RED } else { theme::TEXT_DIM };
            ui.label(RichText::new(text).small().italics().color(color));
        }
    }
}

fn bubble(ui: &mut Ui, who: &str, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(theme::NODE_BG)
        .corner_radius(6)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(who).small().strong().color(color));
            ui.label(text);
        });
    ui.add_space(3.0);
}

fn tool_card(ui: &mut Ui, name: &str, summary: &str, result: Option<&(String, bool)>) {
    let (mark, color) = match result {
        None => ("…", theme::BLUE),
        Some((_, false)) => ("✔", theme::GREEN),
        Some((_, true)) => ("✖", theme::RED),
    };
    let short_name = name.trim_start_matches("mcp__rlab__");
    let title = RichText::new(format!("{mark} {short_name}  {summary}"))
        .monospace()
        .small()
        .color(color);
    egui::CollapsingHeader::new(title)
        .id_salt(ui.next_auto_id())
        .show(ui, |ui| match result {
            Some((text, _)) => {
                ui.label(RichText::new(text).monospace().small());
            }
            None => {
                ui.weak("running…");
            }
        });
}

fn pending_request(ui: &mut Ui, live: &mut LiveSession) -> Option<Action> {
    let request = live.pending.front()?.clone();
    let waiting = live.pending.len();
    let mut action = None;
    egui::Frame::new()
        .fill(theme::ORANGE.gamma_multiply(0.15))
        .stroke(egui::Stroke::new(1.5, theme::ORANGE))
        .corner_radius(8)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if waiting > 1 {
                ui.label(
                    RichText::new(format!("1 of {waiting} waiting"))
                        .small()
                        .color(theme::TEXT_DIM),
                );
            }
            action = if request.tool_name == ASK_TOOL {
                question_form(ui, &request.input, &mut live.answer_draft)
            } else {
                permission_form(ui, &request.display_name, &request.input)
            };
        });
    action
}

fn question_form(ui: &mut Ui, input: &serde_json::Value, draft: &mut String) -> Option<Action> {
    let mut action = None;
    if let Some(header) = input["header"].as_str() {
        ui.label(RichText::new(header).small().color(theme::ORANGE));
    }
    ui.label(
        RichText::new(
            input["question"]
                .as_str()
                .unwrap_or("The agent has a question."),
        )
        .strong(),
    );
    for option in input["options"].as_array().into_iter().flatten() {
        let label = option["label"].as_str().unwrap_or_default();
        let description = option["description"].as_str().unwrap_or_default();
        let button = ui.button(RichText::new(label).strong());
        if !description.is_empty() {
            ui.label(RichText::new(description).small().color(theme::TEXT_DIM));
        }
        if button.clicked() {
            action = Some(Action::Resolve {
                allow: true,
                answer: Some(label.to_string()),
            });
        }
    }
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(draft)
                .hint_text("or type your own answer")
                .desired_width(220.0),
        );
        if ui
            .add_enabled(!draft.trim().is_empty(), egui::Button::new("Answer"))
            .clicked()
        {
            action = Some(Action::Resolve {
                allow: true,
                answer: Some(draft.trim().to_string()),
            });
        }
        if ui.button("Skip").clicked() {
            action = Some(Action::Resolve {
                allow: false,
                answer: None,
            });
        }
    });
    action
}

fn permission_form(ui: &mut Ui, display_name: &str, input: &serde_json::Value) -> Option<Action> {
    ui.label(RichText::new(format!("The agent wants to use {display_name}")).strong());
    let detail = input["command"].as_str().map_or_else(
        || serde_json::to_string_pretty(input).unwrap_or_default(),
        str::to_string,
    );
    egui::ScrollArea::vertical()
        .id_salt("permission-detail")
        .max_height(90.0)
        .show(ui, |ui| {
            ui.label(RichText::new(detail).monospace().small());
        });
    let mut action = None;
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new("Allow").strong().color(theme::GREEN))
            .clicked()
        {
            action = Some(Action::Resolve {
                allow: true,
                answer: None,
            });
        }
        if ui.button(RichText::new("Deny").color(theme::RED)).clicked() {
            action = Some(Action::Resolve {
                allow: false,
                answer: None,
            });
        }
    });
    action
}

fn input(ui: &mut Ui, live: &mut LiveSession) -> Option<Action> {
    let enabled = live.running() && live.pending.is_empty();
    let editor = egui::TextEdit::multiline(&mut live.draft)
        .hint_text("Message the agent (Ctrl+Enter to send)")
        .desired_rows(3)
        .desired_width(f32::INFINITY);
    let response = ui.add_enabled(enabled, editor);
    let ctrl_enter =
        response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.ctrl);
    let clicked = ui
        .add_enabled(
            enabled && !live.draft.trim().is_empty(),
            egui::Button::new("Send"),
        )
        .clicked();
    if (clicked || ctrl_enter) && !live.draft.trim().is_empty() {
        return Some(Action::Send(
            std::mem::take(&mut live.draft).trim().to_string(),
        ));
    }
    None
}
