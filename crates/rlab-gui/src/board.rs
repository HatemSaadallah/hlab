//! The board: every card grouped by status, with a progress bar through its playbook.

use egui::{Color32, CornerRadius, RichText, Sense, Ui, vec2};
use rlab_core::card::{Card, Status};
use rlab_core::project::Project;

use crate::state::Progress;
use crate::theme;

/// Draw the board and return the id of the card the user clicked.
pub fn show(
    ui: &mut Ui,
    project: &Project,
    progress: &std::collections::HashMap<String, Progress>,
    selected: Option<&str>,
) -> Option<String> {
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("board")
        .show(ui, |ui| {
            for status in Status::COLUMNS {
                let cards: Vec<&Card> = project
                    .cards
                    .iter()
                    .filter(|card| column_of(card.meta.status) == status)
                    .collect();
                let heading =
                    RichText::new(format!("{}  {}", status.name().to_uppercase(), cards.len()))
                        .color(theme::status_color(status))
                        .strong();
                egui::CollapsingHeader::new(heading)
                    .id_salt(status.name())
                    .default_open(status != Status::Done || cards.len() < 6)
                    .show(ui, |ui| {
                        for card in cards {
                            let is_selected = selected == Some(card.meta.id.as_str());
                            if card_row(ui, card, progress.get(&card.meta.id), is_selected) {
                                clicked = Some(card.meta.id.clone());
                            }
                        }
                    });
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

fn card_row(ui: &mut Ui, card: &Card, progress: Option<&Progress>, selected: bool) -> bool {
    let frame = egui::Frame::new()
        .fill(if selected {
            theme::NODE_BG.gamma_multiply(1.6)
        } else {
            theme::NODE_BG
        })
        .corner_radius(CornerRadius::same(8))
        .inner_margin(8.0)
        .stroke(if selected {
            egui::Stroke::new(1.5, theme::SELECTED)
        } else {
            egui::Stroke::NONE
        });
    let response = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::kind_icon(card.meta.kind));
                ui.label(
                    RichText::new(&card.meta.id)
                        .monospace()
                        .small()
                        .color(theme::TEXT_DIM),
                );
            });
            ui.label(RichText::new(&card.meta.title).color(Color32::from_gray(230)));
            if let Some(progress) = progress {
                progress_bar(ui, progress);
            }
        })
        .response;
    ui.add_space(4.0);
    response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn progress_bar(ui: &mut Ui, progress: &Progress) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), theme::EDGE.gamma_multiply(0.5));
    let fraction = progress.done as f32 / progress.total.max(1) as f32;
    let mut done = rect;
    done.set_width(rect.width() * fraction);
    painter.rect_filled(done, CornerRadius::same(3), theme::GREEN);
    let label = format!(
        "{}/{} steps · {}",
        progress.done,
        progress.total,
        theme::node_state_name(progress.current)
    );
    ui.label(
        RichText::new(label)
            .small()
            .color(theme::node_color(progress.current)),
    );
}
