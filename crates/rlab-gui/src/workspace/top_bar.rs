//! The top bar: brand, project switcher and breadcrumb, status pills and actions.

use egui::{RichText, Ui};

use crate::state::Studio;
use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;
use crate::workspace::projects;

pub fn top_bar(ui: &mut Ui, studio: &mut Studio) {
    let frame = egui::Frame::new()
        .fill(theme::BG_PANEL)
        .inner_margin(egui::Margin::symmetric(14, 8))
        .stroke(egui::Stroke::new(1.0, theme::BORDER));
    egui::Panel::top("top").frame(frame).show(ui, |ui| {
        ui.horizontal(|ui| {
            brand(ui);
            ui.add_space(6.0);
            breadcrumb(ui, studio);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button(ui, icons::GEAR, "Settings").clicked() {
                    studio.settings.open = true;
                }
                if kit::icon_button(ui, icons::REFRESH, "Reload project files (F5)").clicked() {
                    studio.reload();
                }
                if kit::button(ui, icons::DATABASE, "Data & models").clicked() {
                    studio.data.open = true;
                }
                if kit::button(ui, icons::SLIDERS, "Playbooks").clicked() {
                    studio.playbooks.open = true;
                }
                if let Some((branch, changes)) = studio.git_summary.clone() {
                    let label = if changes == 0 {
                        branch
                    } else {
                        format!("{branch} · {changes}")
                    };
                    let color = if changes == 0 {
                        theme::TEXT_SECONDARY
                    } else {
                        theme::WARNING
                    };
                    if kit::pill(ui, icons::GIT_BRANCH, &label, color)
                        .interact(egui::Sense::click())
                        .on_hover_text("Open Git: changes, diff, commit, push and pull")
                        .clicked()
                    {
                        studio.git.open = true;
                    }
                }
                ui.add_space(4.0);
                crate::runs::gpu_strip::gpu_strip(ui, studio);
                let checking = studio.checks.running_count();
                if checking > 0 {
                    kit::pill(
                        ui,
                        icons::SEAL_CHECK,
                        &format!("Checker reviewing {checking}"),
                        theme::CYAN,
                    );
                }
                let limited = studio
                    .live
                    .values()
                    .any(|live| live.limit_hit && live.snooze_until.is_none());
                if limited
                    && kit::pill(ui, icons::WARNING, "Limit reached", theme::DANGER)
                        .interact(egui::Sense::click())
                        .on_hover_text("Choose: snooze, switch model, or use an API key")
                        .clicked()
                {
                    for live in studio.live.values_mut() {
                        live.limit_dismissed = false;
                    }
                }
                let waiting = studio
                    .live
                    .values()
                    .filter(|live| !live.pending.is_empty())
                    .count();
                if waiting > 0 {
                    kit::pill(
                        ui,
                        icons::WARNING,
                        &format!("{waiting} waiting for you"),
                        theme::WARNING,
                    );
                }
            });
        });
        if let Some(error) = &studio.error {
            ui.label(RichText::new(format!("{}  {error}", icons::WARNING)).color(theme::DANGER));
        }
    });
}

pub fn brand(ui: &mut Ui) {
    kit::icon_chip(ui, icons::SPARKLE, theme::ACCENT, 24.0);
    ui.label(
        RichText::new("rlab")
            .font(theme::semibold(15.0))
            .color(theme::TEXT_PRIMARY),
    );
}

pub fn breadcrumb(ui: &mut Ui, studio: &mut Studio) {
    let folder = studio
        .root
        .canonicalize()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| studio.root.display().to_string());
    ui.label(kit::muted("/"));
    let label = if studio.has_project() {
        folder
    } else {
        "Open a project".to_string()
    };
    if let Some(request) = projects::menu(ui, &label, &mut studio.new_project) {
        studio.handle(request);
    }
    let card = studio
        .view
        .as_ref()
        .and_then(|view| studio.project.as_ref()?.card(&view.card_id));
    if let Some(card) = card {
        ui.label(kit::muted("/"));
        ui.label(
            RichText::new(&card.meta.title)
                .font(theme::medium(13.0))
                .color(theme::TEXT_PRIMARY),
        );
    }
}
