//! The card's review: run or retry the checker, and the latest verdict's findings.

use egui::{RichText, Ui};

use crate::state::Studio;
use crate::ui::theme;

/// The card's review: run or retry the checker, and the latest verdict's findings.
/// The card's review: run or retry the checker, and the latest verdict's findings.
pub fn checker_section(ui: &mut Ui, studio: &mut Studio, card_id: &str, ctx: &egui::Context) {
    use rlab_core::project::card::Status;
    let status = studio
        .project
        .as_ref()
        .and_then(|project| project.card(card_id))
        .map(|card| card.meta.status);
    let latest = rlab_core::checker::latest_record(&studio.root, card_id);
    if status != Some(Status::Check) && matches!(latest, Ok(None)) {
        return;
    }
    egui::Frame::new()
        .fill(theme::NODE_BG)
        .corner_radius(6)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Checker").strong());
            if studio.checks.is_running(card_id) {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new());
                    ui.label("Reviewing the card…");
                });
            } else if status == Some(Status::Check) && ui.button("Run checker").clicked() {
                studio.checks.start(&studio.root, card_id, ctx);
            }
            if let Some(error) = studio.checks.last_error.get(card_id) {
                ui.label(
                    RichText::new(format!("The checker could not run: {error}")).color(theme::RED),
                );
            }
            match latest {
                Ok(Some(record)) => verdict_view(ui, &record),
                Ok(None) => {}
                Err(err) => {
                    ui.label(RichText::new(err.to_string()).color(theme::RED));
                }
            }
        });
    ui.add_space(6.0);
}

pub fn verdict_view(ui: &mut Ui, record: &rlab_core::checker::verdict::CheckRecord) {
    let (word, color) = if record.passed {
        ("PASS", theme::GREEN)
    } else {
        ("FAIL", theme::RED)
    };
    ui.label(
        RichText::new(format!("Verdict {:03}: {word}", record.number))
            .color(color)
            .strong(),
    );
    for result in &record.results {
        ui.label(RichText::new(format!("{}: {}", result.checker, result.verdict.summary)).small());
        for finding in &result.verdict.findings {
            let color = match finding.severity {
                rlab_core::checker::verdict::Severity::Blocker
                | rlab_core::checker::verdict::Severity::Major => theme::RED,
                rlab_core::checker::verdict::Severity::Minor => theme::ORANGE,
            };
            ui.label(
                RichText::new(format!(
                    "⏺ {:?} {}: {}",
                    finding.severity, finding.file, finding.message
                ))
                .small()
                .color(color),
            );
        }
    }
}
