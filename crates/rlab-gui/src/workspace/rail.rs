//! The navigation rail: a slim column of icons on the far left for the studio's
//! views and tools, so the top bar only shows where you are and what is running.

use egui::Ui;

use crate::state::Studio;
use crate::ui::{icons, kit, theme};

pub fn rail(ui: &mut Ui, studio: &mut Studio) {
    let frame = egui::Frame::new()
        .fill(theme::BG_BASE)
        .inner_margin(egui::Margin::symmetric(7, 10))
        .stroke(egui::Stroke::new(1.0, theme::BORDER));
    egui::Panel::left("rail")
        .resizable(false)
        .exact_size(52.0)
        .frame(frame)
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                kit::icon_chip(ui, icons::SPARKLE, theme::ACCENT, 34.0);
                ui.add_space(10.0);
                tools(ui, studio);
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    if kit::rail_button(ui, icons::GEAR, "Settings", studio.settings.open, 0)
                        .clicked()
                    {
                        studio.settings.open = !studio.settings.open;
                    }
                    if kit::rail_button(ui, icons::REFRESH, "Reload project files (F5)", false, 0)
                        .clicked()
                    {
                        studio.reload();
                    }
                });
            });
        });
}

fn tools(ui: &mut Ui, studio: &mut Studio) {
    let any_window = studio.data.open || studio.git.open || studio.playbooks.open;
    if kit::rail_button(ui, icons::KANBAN, "Board and flow", !any_window, 0).clicked() {
        studio.data.open = false;
        studio.git.open = false;
        studio.playbooks.open = false;
    }
    if kit::rail_button(ui, icons::DATABASE, "Data & models", studio.data.open, 0).clicked() {
        studio.data.open = !studio.data.open;
    }
    let changes = studio
        .git_summary
        .as_ref()
        .map_or(0, |(_, changes)| *changes);
    let git_tip = studio.git_summary.as_ref().map_or(
        "Git (not a repository yet)".to_string(),
        |(branch, changes)| format!("Git: {branch}, {changes} changed"),
    );
    if kit::rail_button(ui, icons::GIT_BRANCH, &git_tip, studio.git.open, changes).clicked() {
        studio.git.open = !studio.git.open;
    }
    if kit::rail_button(ui, icons::SLIDERS, "Playbooks", studio.playbooks.open, 0).clicked() {
        studio.playbooks.open = !studio.playbooks.open;
    }
}
