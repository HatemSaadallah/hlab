//! The GPU pill in the top bar: load and memory with sparklines.

use egui::{RichText, Ui};

use crate::state::Studio;
use crate::ui::theme;

/// The card's review: run or retry the checker, and the latest verdict's findings.
/// GPU name, load, memory and temperature, with a sparkline of recent load.
pub fn gpu_strip(ui: &mut Ui, studio: &Studio) {
    let Some(monitor) = &studio.monitor else {
        return;
    };
    let Some(gpu) = &monitor.gpu else {
        crate::ui::kit::pill(ui, crate::ui::icons::CPU, "No GPU", theme::TEXT_MUTED);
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
                ui.label(RichText::new(crate::ui::icons::CPU).color(theme::SUCCESS));
                ui.label(
                    RichText::new(format!("{:.0}%", gpu.util_percent)).font(theme::medium(12.0)),
                );
                sparkline(ui, &monitor.util_history, theme::SUCCESS);
                ui.label(RichText::new(crate::ui::icons::MEMORY).color(theme::STALE));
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
