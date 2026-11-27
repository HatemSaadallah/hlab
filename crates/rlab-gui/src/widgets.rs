//! Smaller studio widgets: the checker section, the GPU strip and sparklines.

use egui::{RichText, Ui};

use crate::state::Studio;
use crate::theme;

/// The card's review: run or retry the checker, and the latest verdict's findings.
pub fn checker_section(ui: &mut Ui, studio: &mut Studio, card_id: &str, ctx: &egui::Context) {
    use rlab_core::card::Status;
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

/// GPU name, load, memory and temperature, with a sparkline of recent load.
pub fn gpu_strip(ui: &mut Ui, studio: &Studio) {
    let Some(monitor) = &studio.monitor else {
        return;
    };
    let Some(gpu) = &monitor.gpu else {
        crate::kit::pill(ui, crate::icons::CPU, "No GPU", theme::TEXT_MUTED);
        return;
    };
    let short = gpu
        .name
        .trim_start_matches("NVIDIA ")
        .trim_start_matches("GeForce ")
        .trim_end_matches(" Laptop GPU");
    let details = format!(
        "{short}\nload {:.0}%  ·  memory {:.1} of {:.1} GB  ·  {:.0}°C  ·  {:.0} W",
        gpu.util_percent,
        gpu.mem_used_mib / 1024.0,
        gpu.mem_total_mib / 1024.0,
        gpu.temp_c,
        gpu.power_w
    );
    let frame = egui::Frame::new()
        .fill(theme::BG_SURFACE)
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(9, 3));
    frame
        .show(ui, |ui| {
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(egui::vec2(250.0, 20.0), layout, |ui| {
                ui.label(RichText::new(crate::icons::CPU).color(theme::SUCCESS));
                ui.label(
                    RichText::new(format!("{:.0}%", gpu.util_percent)).font(theme::medium(12.0)),
                );
                sparkline(ui, &monitor.util_history, theme::SUCCESS);
                ui.label(RichText::new(crate::icons::MEMORY).color(theme::STALE));
                let memory = format!(
                    "{:.1}/{:.0} GB",
                    gpu.mem_used_mib / 1024.0,
                    gpu.mem_total_mib / 1024.0
                );
                ui.label(RichText::new(memory).font(theme::medium(12.0)));
                sparkline(ui, &monitor.mem_history, theme::STALE);
            });
        })
        .response
        .on_hover_text(details);
}

/// A small filled line chart of the last minute or so, 0 to 100.
pub fn sparkline(ui: &mut Ui, values: &std::collections::VecDeque<f32>, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 14.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        egui::Stroke::new(1.0, theme::BORDER),
    );
    if values.len() < 2 {
        return;
    }
    let step = rect.width() / (values.len() - 1) as f32;
    let points: Vec<egui::Pos2> = values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let y = rect.bottom() - rect.height() * (value / 100.0).clamp(0.0, 1.0);
            egui::pos2(rect.left() + index as f32 * step, y)
        })
        .collect();
    painter.add(egui::Shape::line(points, egui::Stroke::new(1.4, color)));
}
