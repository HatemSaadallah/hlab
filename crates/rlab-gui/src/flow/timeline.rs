//! The trace timeline: every recorded event as a marker on a track, grouped into
//! bands by step. Clicking a marker selects that event and its step everywhere else.

use egui::{Align2, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use rlab_core::project::trace::TraceEvent;

use crate::state::Selection;
use crate::ui::theme;

const SPACING: f32 = 30.0;
const HEIGHT: f32 = 64.0;
const TRACK_Y: f32 = 40.0;

/// Draw the timeline and return the index of the event the user clicked.
pub fn show(ui: &mut Ui, trace: &[TraceEvent], selection: &Selection) -> Option<usize> {
    if trace.is_empty() {
        ui.label(crate::ui::kit::muted(
            "No trace events yet. They appear here as the agent works through the steps.",
        ));
        return None;
    }
    let mut clicked = None;
    egui::ScrollArea::horizontal()
        .id_salt("timeline")
        .show(ui, |ui| {
            let width = (trace.len() as f32 + 1.0) * SPACING;
            let size = vec2(width.max(ui.available_width()), HEIGHT);
            let (canvas, painter) = ui.allocate_painter(size, Sense::hover());
            let area = canvas.rect;
            painter.rect_filled(area, CornerRadius::same(theme::RADIUS_MD), theme::BG_BASE);
            let left = area.min.x + SPACING * 0.5;
            draw_step_bands(&painter, trace, area, left, selection);
            let track = area.min.y + TRACK_Y;
            let end = left + trace.len() as f32 * SPACING;
            painter.line_segment(
                [pos2(left, track), pos2(end, track)],
                Stroke::new(1.0, theme::BORDER_STRONG),
            );
            for (index, event) in trace.iter().enumerate() {
                let center = pos2(left + index as f32 * SPACING + SPACING * 0.5, track);
                let hit = Rect::from_center_size(center, vec2(SPACING, 26.0));
                let id = ui.scope_id().with(("trace-event", index));
                let response = ui.interact(hit, id, Sense::click());
                let is_selected = selection.event == Some(index);
                let dimmed = selection
                    .step
                    .as_deref()
                    .is_some_and(|step| step != event.step);
                let mut color = theme::event_color(&event.kind);
                if dimmed {
                    color = color.gamma_multiply(0.28);
                }
                let radius = if is_selected || response.hovered() {
                    7.0
                } else {
                    4.5
                };
                if is_selected {
                    painter.circle_filled(center, radius + 4.0, theme::ACCENT.gamma_multiply(0.25));
                }
                painter.circle(center, radius, color, Stroke::new(1.5, theme::BG_BASE));
                let tip = format!(
                    "{}\n{} · step {}",
                    event.label(),
                    theme::clock(event.ts_ms),
                    event.step
                );
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tip)
                    .clicked()
                {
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
    area: Rect,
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
            pos2(left + start as f32 * SPACING + 2.0, area.min.y + 6.0),
            pos2(left + end as f32 * SPACING - 2.0, area.max.y - 6.0),
        );
        let highlighted = selection.step.as_deref() == Some(step.as_str());
        let (fill, stroke) = if highlighted {
            (
                theme::ACCENT.gamma_multiply(0.14),
                Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.6)),
            )
        } else {
            (theme::BG_SURFACE, Stroke::new(1.0, theme::BORDER))
        };
        painter.rect(
            band,
            CornerRadius::same(theme::RADIUS_SM),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        painter.text(
            band.min + vec2(7.0, 11.0),
            Align2::LEFT_CENTER,
            step.to_uppercase(),
            theme::semibold(9.5),
            if highlighted {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        );
        start = end;
    }
}
