//! Answering the agent: question forms for `ask_user`, and permission requests.

use egui::{RichText, Ui};

use crate::agent::live::{ASK_TOOL, LiveSession};
use crate::agent::panel::Action;
use crate::ui::theme;

pub fn pending_request(ui: &mut Ui, live: &mut LiveSession) -> Option<Action> {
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

pub fn question_form(ui: &mut Ui, input: &serde_json::Value, draft: &mut String) -> Option<Action> {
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

pub fn permission_form(
    ui: &mut Ui,
    display_name: &str,
    input: &serde_json::Value,
) -> Option<Action> {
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
