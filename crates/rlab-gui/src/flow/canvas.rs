//! The flow canvas: a card's playbook as connected step cards on a dot grid, in a
//! snake layout. The running step pulses and a dot travels along the edge into it;
//! clicking a step selects it.

use egui::epaint::{CubicBezierShape, Shadow};
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use rlab_core::project::flow::{FlowNode, NodeState};
use rlab_core::project::playbook::Playbook;

use crate::ui::icons;
use crate::ui::theme;
use rlab_core::types::StepKind;

const NODE_SIZE: Vec2 = vec2(212.0, 86.0);
const GAP: Vec2 = vec2(52.0, 46.0);
const MARGIN: f32 = 32.0;
const HEADER: f32 = 58.0;
const GRID: f32 = 22.0;

/// Draw the flow and return the step id the user clicked, if any.
pub fn show(
    ui: &mut Ui,
    playbook: &Playbook,
    nodes: &[FlowNode],
    selected: Option<&str>,
) -> Option<String> {
    let width = ui.available_width();
    let columns = columns_for(width);
    let rows = nodes.len().div_ceil(columns).max(1);
    let height = HEADER + MARGIN * 2.0 + rows as f32 * NODE_SIZE.y + (rows - 1) as f32 * GAP.y;
    let size = vec2(width, height.max(ui.available_height()));
    let (canvas, painter) = ui.allocate_painter(size, Sense::hover());
    let area = canvas.rect;
    painter.rect_filled(area, CornerRadius::ZERO, theme::BG_BASE);
    dot_grid(&painter, area);
    header(&painter, area, playbook, nodes);

    let origin = area.min + vec2(MARGIN, HEADER + MARGIN * 0.6);
    let rects: Vec<Rect> = (0..nodes.len())
        .map(|index| node_rect(origin, index, columns))
        .collect();
    let time = ui.input(|input| input.time) as f32;
    for (index, pair) in rects.windows(2).enumerate() {
        let states = (nodes[index].state, nodes[index + 1].state);
        draw_edge(&painter, pair[0], pair[1], states, time);
    }
    let mut clicked = None;
    for (index, (node, rect)) in nodes.iter().zip(&rects).enumerate() {
        let id = ui.scope_id().with(("flow-node", index));
        let response = ui.interact(*rect, id, Sense::click());
        let look = Look {
            selected: selected == Some(node.step_id.as_str()),
            hovered: response.hovered(),
            time,
        };
        draw_node(&painter, node, index, *rect, look);
        let summary = &playbook.steps[index].summary;
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(hover_text(node, summary));
        if response.clicked() {
            clicked = Some(node.step_id.clone());
        }
    }
    if nodes.iter().any(|node| animated(node.state)) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    clicked
}

fn columns_for(width: f32) -> usize {
    let usable = width - MARGIN * 2.0 + GAP.x;
    ((usable / (NODE_SIZE.x + GAP.x)).floor() as usize).max(1)
}

/// Snake layout: even rows run left to right, odd rows right to left, so each edge
/// between rows is a short vertical drop.
fn node_rect(origin: Pos2, index: usize, columns: usize) -> Rect {
    let row = index / columns;
    let position_in_row = index % columns;
    let column = if row.is_multiple_of(2) {
        position_in_row
    } else {
        columns - 1 - position_in_row
    };
    let min = origin
        + vec2(
            column as f32 * (NODE_SIZE.x + GAP.x),
            row as f32 * (NODE_SIZE.y + GAP.y),
        );
    Rect::from_min_size(min, NODE_SIZE)
}

fn dot_grid(painter: &Painter, area: Rect) {
    let color = theme::BORDER;
    let mut y = area.top() + GRID / 2.0;
    while y < area.bottom() {
        let mut x = area.left() + GRID / 2.0;
        while x < area.right() {
            painter.circle_filled(pos2(x, y), 0.9, color);
            x += GRID;
        }
        y += GRID;
    }
}

fn header(painter: &Painter, area: Rect, playbook: &Playbook, nodes: &[FlowNode]) {
    let left = area.left() + MARGIN;
    painter.text(
        pos2(left, area.top() + 24.0),
        Align2::LEFT_CENTER,
        format!("{}  {}", icons::FLOW, playbook.title),
        theme::semibold(16.0),
        theme::TEXT_PRIMARY,
    );
    painter.text(
        pos2(left, area.top() + 45.0),
        Align2::LEFT_CENTER,
        &playbook.summary,
        FontId::proportional(12.5),
        theme::TEXT_MUTED,
    );
    let done = nodes
        .iter()
        .filter(|node| node.state == NodeState::Done)
        .count();
    painter.text(
        pos2(area.right() - MARGIN, area.top() + 24.0),
        Align2::RIGHT_CENTER,
        format!("{done} of {} steps done", nodes.len()),
        theme::medium(12.5),
        theme::TEXT_SECONDARY,
    );
}

fn animated(state: NodeState) -> bool {
    matches!(state, NodeState::Active | NodeState::NeedsYou)
}

fn edge_points(from: Rect, to: Rect) -> [Pos2; 4] {
    let same_row = (from.center().y - to.center().y).abs() < 1.0;
    if !same_row {
        let (start, end) = (from.center_bottom(), to.center_top());
        let bend = (end.y - start.y) * 0.5;
        return [start, start + vec2(0.0, bend), end - vec2(0.0, bend), end];
    }
    let rightward = to.center().x > from.center().x;
    let (start, end) = if rightward {
        (from.right_center(), to.left_center())
    } else {
        (from.left_center(), to.right_center())
    };
    let bend = (end.x - start.x) * 0.5;
    [start, start + vec2(bend, 0.0), end - vec2(bend, 0.0), end]
}

fn draw_edge(painter: &Painter, from: Rect, to: Rect, states: (NodeState, NodeState), time: f32) {
    let (source, target) = states;
    let points = edge_points(from, to);
    let color = match (source, target) {
        (NodeState::Done, NodeState::Done) => theme::SUCCESS.gamma_multiply(0.55),
        (NodeState::Done, next) => theme::node_color(next).gamma_multiply(0.85),
        _ => theme::BORDER_STRONG,
    };
    let stroke = Stroke::new(1.6, color);
    let curve = CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke);
    painter.add(curve.clone());
    let end = points[3];
    let direction = (points[3] - points[2]).normalized();
    let normal = vec2(-direction.y, direction.x);
    let back = end - direction * 7.0;
    let tip = vec![end, back + normal * 4.0, back - normal * 4.0];
    painter.add(egui::Shape::convex_polygon(tip, color, Stroke::NONE));
    if source == NodeState::Done && animated(target) {
        let progress = (time * 0.6).fract();
        let dot = curve.sample(progress);
        let target_color = theme::node_color(target);
        painter.circle_filled(dot, 6.0, target_color.gamma_multiply(0.25));
        painter.circle_filled(dot, 3.2, target_color);
    }
}

#[derive(Clone, Copy)]
struct Look {
    selected: bool,
    hovered: bool,
    time: f32,
}

fn draw_node(painter: &Painter, node: &FlowNode, index: usize, rect: Rect, look: Look) {
    let color = theme::node_color(node.state);
    let radius = CornerRadius::same(if node.kind == StepKind::Ask { 16 } else { 10 });
    let shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    painter.add(shadow.as_shape(rect, radius));
    if animated(node.state) {
        let pulse = (look.time * 2.4).sin() * 0.5 + 0.5;
        let glow = rect.expand(2.0 + pulse * 4.0);
        painter.rect_filled(glow, radius, color.gamma_multiply(0.10 + pulse * 0.12));
    }
    let fill = if look.hovered {
        theme::BG_RAISED
    } else {
        theme::BG_SURFACE
    };
    let border = match (look.selected, node.state) {
        (true, _) => Stroke::new(1.5, theme::ACCENT),
        (false, NodeState::Pending) => Stroke::new(1.0, theme::BORDER),
        (false, _) => Stroke::new(1.0, color.gamma_multiply(0.55)),
    };
    painter.rect(rect, radius, fill, border, StrokeKind::Inside);
    if node.kind == StepKind::Check {
        let inner = Stroke::new(1.0, color.gamma_multiply(0.35));
        painter.rect_stroke(rect.shrink(4.0), radius, inner, StrokeKind::Inside);
    }
    node_content(painter, node, index, rect, color);
}

fn node_content(painter: &Painter, node: &FlowNode, index: usize, rect: Rect, color: Color32) {
    let chip = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(26.0, 26.0));
    painter.rect_filled(
        chip,
        CornerRadius::same(theme::RADIUS_SM),
        theme::tint(color),
    );
    let icon_font = FontId::proportional(15.0);
    painter.text(
        chip.center(),
        Align2::CENTER_CENTER,
        theme::step_icon(node.kind),
        icon_font,
        color,
    );
    let kind = theme::step_kind_name(node.kind).to_uppercase();
    painter.text(
        pos2(chip.right() + 10.0, chip.top() + 6.0),
        Align2::LEFT_CENTER,
        format!("STEP {:02} · {kind}", index + 1),
        theme::semibold(9.5),
        theme::TEXT_MUTED,
    );
    painter.text(
        pos2(chip.right() + 10.0, chip.top() + 21.0),
        Align2::LEFT_CENTER,
        &node.title,
        theme::semibold(13.5),
        theme::TEXT_PRIMARY,
    );
    state_pill(
        painter,
        pos2(rect.left() + 12.0, rect.bottom() - 21.0),
        node.state,
    );
    if !node.events.is_empty() {
        painter.text(
            pos2(rect.right() - 12.0, rect.bottom() - 21.0),
            Align2::RIGHT_CENTER,
            format!("{}  {}", icons::LIST_CHECKS, node.events.len()),
            FontId::proportional(11.5),
            theme::TEXT_MUTED,
        );
    }
}

fn state_pill(painter: &Painter, left_center: Pos2, state: NodeState) {
    let color = theme::node_color(state);
    let text = format!(
        "{}  {}",
        theme::node_state_icon(state),
        theme::node_state_name(state)
    );
    let galley = painter.layout_no_wrap(text, theme::medium(11.0), color);
    let size = galley.size() + vec2(14.0, 6.0);
    let pill = Rect::from_min_size(left_center - vec2(0.0, size.y / 2.0), size);
    painter.rect_filled(pill, CornerRadius::same(9), theme::tint(color));
    painter.galley(pill.min + vec2(7.0, 3.0), galley, color);
}

fn hover_text(node: &FlowNode, summary: &str) -> String {
    format!(
        "{}  ({}, {})\n{}",
        node.title,
        theme::step_kind_name(node.kind),
        theme::node_state_name(node.state),
        summary
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_layout_reverses_odd_rows() {
        let origin = Pos2::ZERO;
        let first_row_last = node_rect(origin, 2, 3);
        let second_row_first = node_rect(origin, 3, 3);
        assert_eq!(first_row_last.min.x, second_row_first.min.x);
        assert!(second_row_first.min.y > first_row_last.min.y);
    }

    #[test]
    fn narrow_canvas_still_has_one_column() {
        assert_eq!(columns_for(10.0), 1);
    }
}
