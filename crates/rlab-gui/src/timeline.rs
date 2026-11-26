//! The trace timeline: every recorded event as a marker, grouped into bands by step.
//! Clicking a marker selects that event and its step everywhere else in the studio.

use egui::{Align2, CornerRadius, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use rlab_core::trace::TraceEvent;

use crate::state::Selection;
use crate::theme;

const SPACING: f32 = 34.0;
const HEIGHT: f32 = 74.0;
const MARKER_Y: f32 = 46.0;

/// Draw the timeline and return the index of the event the user clicked.
pub fn show(ui: &mut Ui, trace: &[TraceEvent], selection: &Selection) -> Option<usize> {
    if trace.is_empty() {
        ui.weak("No trace events yet. They appear here as the agent works through the steps.");
        return None;
    }
    let mut clicked = None;
    egui::ScrollArea::horizontal()
        .id_salt("timeline")
        .show(ui, |ui| {
            let width = (trace.len() as f32 + 1.0) * SPACING;
            let (canvas, painter) = ui.allocate_painter(
                vec2(width.max(ui.available_width()), HEIGHT),
                Sense::hover(),
            );
            painter.rect_filled(canvas.rect, CornerRadius::ZERO, theme::CANVAS_BG);
            let left = canvas.rect.min.x + SPACING * 0.5;
            draw_step_bands(&painter, trace, canvas.rect, left, selection);
            for (index, event) in trace.iter().enumerate() {
                let center = pos2(
                    left + index as f32 * SPACING + SPACING * 0.5,
                    canvas.rect.min.y + MARKER_Y,
                );
                let hit = Rect::from_center_size(center, vec2(SPACING, 28.0));
                let response = ui.interact(
                    hit,
                    ui.scope_id().with(("trace-event", index)),
                    Sense::click(),
                );
                let is_selected = selection.event == Some(index);
                let dimmed = selection
                    .step
                    .as_deref()
                    .is_some_and(|step| step != event.step);
                let mut color = theme::event_color(&event.kind);
                if dimmed {
                    color = color.gamma_multiply(0.3);
                }
                let radius = if is_selected || response.hovered() {
                    9.0
                } else {
                    6.0
                };
                let stroke = if is_selected {
                    Stroke::new(2.0, theme::SELECTED)
                } else {
                    Stroke::NONE
                };
                painter.circle(center, radius, color, stroke);
                let tip = format!(
                    "{}\n{} · step {}",
                    event.label(),
                    theme::clock(event.ts_ms),
                    event.step
                );
                if response.on_hover_text(tip).clicked() {
                    clicked = Some(index);
                }
            }
        });
    clicked
}

/// Shaded bands behind consecutive events of the same step, labelled with the step.
fn draw_step_bands(
    painter: &egui::Painter,
    trace: &[TraceEvent],
    canvas: Rect,
    left: f32,
    selection: &Selection,
) {
    let mut start = 0;
    while start < trace.len() {
        let step = &trace[start].step;
        let end = trace[start..]
            .iter()
            .position(|event| &event.step != step)
            .map_or(trace.len(), |offset| start + offset);
        let band = Rect::from_min_max(
            pos2(left + start as f32 * SPACING + 2.0, canvas.min.y + 6.0),
            pos2(left + end as f32 * SPACING - 2.0, canvas.max.y - 6.0),
        );
        let highlighted = selection.step.as_deref() == Some(step.as_str());
        let fill = if highlighted {
            theme::BLUE.gamma_multiply(0.25)
        } else {
            theme::NODE_BG
        };
        painter.rect_filled(band, CornerRadius::same(6), fill);
        painter.text(
            band.min + vec2(6.0, 10.0),
            Align2::LEFT_CENTER,
            step,
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
        start = end;
    }
}
