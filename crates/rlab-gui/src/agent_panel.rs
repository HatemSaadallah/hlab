//! The agent panel: talk to the card's agent, answer its questions and permission
//! requests, watch plan usage, and decide what to do when the limit runs out.

use egui::{Color32, RichText, Ui};
use rlab_core::agent::Backend;

use crate::limit_panel::{limit_banner, usage_meters};
use crate::live::{ChatItem, LiveSession};
use crate::request_forms::pending_request;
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
    /// Start agents for every unfinished child card of a sweep.
    StartSweep,
    Stop,
    Interrupt,
    Send(String),
    Resolve {
        allow: bool,
        answer: Option<String>,
    },
    SwitchModel(String),
    UseApi {
        key: String,
        key_command: String,
    },
    Snooze,
    CancelSnooze,
}

pub fn show(
    ui: &mut Ui,
    live: Option<&mut LiveSession>,
    settings: &mut AgentSettings,
    card: &rlab_core::card::Card,
    queued: bool,
) -> Option<Action> {
    let mut sweep = None;
    if card.meta.kind == rlab_core::card::Kind::Sweep
        && ui
            .button("Start agents for the child cards")
            .on_hover_text("Each child gets its own agent, up to [agents] max_sessions at once; the rest wait in a queue.")
            .clicked()
    {
        sweep = Some(Action::StartSweep);
    }
    if queued {
        ui.label(RichText::new("Queued: waiting for a free agent slot.").color(theme::ORANGE));
    }
    let Some(live) = live else {
        return sweep.or(not_started(ui, settings));
    };
    if sweep.is_some() {
        return sweep;
    }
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

pub fn model_picker(ui: &mut Ui, model: &mut String, id: &str) {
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

fn chat_item(ui: &mut Ui, item: &ChatItem) {
    match item {
        ChatItem::User(text) => bubble(ui, "You", text, theme::BLUE),
        ChatItem::Agent(text) => bubble(ui, "Agent", text, theme::GREEN),
        ChatItem::Tool {
            name,
            summary,
            result,
            nested,
            ..
        } => {
            if *nested {
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        tool_card(ui, &format!("(sub) {name}"), summary, result.as_ref())
                    });
                });
            } else {
                tool_card(ui, name, summary, result.as_ref());
            }
        }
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
