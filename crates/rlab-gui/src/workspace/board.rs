//! The board: every card grouped by status, each with its kind, title and progress.

use std::collections::HashMap;

use egui::{CornerRadius, RichText, Sense, Ui};
use rlab_core::project::Project;
use rlab_core::project::card::Card;

use crate::state::Progress;
use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;
use rlab_core::types::Status;

/// Draw the board and return the id of the card the user clicked.
pub fn show(
    ui: &mut Ui,
    project: &Project,
    progress: &HashMap<String, Progress>,
    selected: Option<&str>,
) -> Option<String> {
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("board")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for status in Status::COLUMNS {
                let cards: Vec<&Card> = project
                    .cards
                    .iter()
                    .filter(|card| column_of(card.meta.status) == status)
                    .collect();
                column_header(ui, status, cards.len());
                for card in cards {
                    let is_selected = selected == Some(card.meta.id.as_str());
                    if card_row(ui, card, progress.get(&card.meta.id), is_selected) {
                        clicked = Some(card.meta.id.clone());
                    }
                }
                ui.add_space(6.0);
            }
        });
    clicked
}

/// Side states (blocked, needs-you, abandoned) are shown in the nearest column.
fn column_of(status: Status) -> Status {
    match status {
        Status::NeedsYou | Status::Blocked => Status::Implement,
        Status::Abandoned => Status::Stale,
        other => other,
    }
}

fn column_header(ui: &mut Ui, status: Status, count: usize) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(icons::CIRCLE)
                .size(10.0)
                .color(theme::status_color(status)),
        );
        ui.label(
            RichText::new(theme::status_title(status).to_uppercase())
                .font(theme::semibold(10.5))
                .extra_letter_spacing(0.8)
                .color(theme::TEXT_SECONDARY),
        );
        ui.label(kit::muted(count.to_string()).size(11.0));
    });
}

fn card_row(ui: &mut Ui, card: &Card, progress: Option<&Progress>, selected: bool) -> bool {
    let response = kit::card(selected)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                kit::icon_chip(
                    ui,
                    theme::kind_icon(card.meta.kind),
                    theme::kind_color(card.meta.kind),
                    22.0,
                );
                ui.vertical(|ui| {
                    ui.label(kit::mono(&card.meta.id).size(10.5).color(theme::TEXT_MUTED));
                    ui.label(
                        RichText::new(&card.meta.title)
                            .font(theme::medium(13.0))
                            .color(theme::TEXT_PRIMARY),
                    );
                });
            });
            if let Some(progress) = progress {
                ui.add_space(2.0);
                let fraction = progress.done as f32 / progress.total.max(1) as f32;
                kit::progress(ui, fraction, theme::node_color(progress.current));
                ui.horizontal(|ui| {
                    let state = theme::node_color(progress.current);
                    let text = format!(
                        "{} {}",
                        theme::node_state_icon(progress.current),
                        theme::node_state_name(progress.current)
                    );
                    ui.label(RichText::new(text).size(11.0).color(state));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            kit::muted(format!("{}/{}", progress.done, progress.total)).size(11.0),
                        );
                    });
                });
            }
        })
        .response;
    if selected {
        let bar =
            egui::Rect::from_min_size(response.rect.min, egui::vec2(3.0, response.rect.height()));
        ui.painter().rect_filled(
            bar,
            CornerRadius {
                nw: 8,
                sw: 8,
                ne: 0,
                se: 0,
            },
            theme::ACCENT,
        );
    }
    ui.add_space(4.0);
    response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
