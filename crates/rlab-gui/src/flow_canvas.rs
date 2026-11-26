//! The flow canvas: a card's playbook drawn as connected nodes in a snake layout,
//! coloured by state. The active step pulses; clicking a node selects its step.

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2,
    vec2,
};
use rlab_core::flow::{FlowNode, NodeState};
use rlab_core::playbook::{Playbook, StepKind};

use crate::theme;

const NODE_SIZE: Vec2 = vec2(178.0, 70.0);
const GAP: Vec2 = vec2(56.0, 54.0);
const MARGIN: f32 = 28.0;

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
    let height = MARGIN * 2.0 + rows as f32 * NODE_SIZE.y + (rows - 1) as f32 * GAP.y + 40.0;
    let (canvas, painter) = ui.allocate_painter(
        vec2(width, height.max(ui.available_height())),
        Sense::hover(),
    );
    painter.rect_filled(canvas.rect, CornerRadius::ZERO, theme::CANVAS_BG);

    let title = format!("{}  ·  {}", playbook.title, playbook.summary);
    painter.text(
        canvas.rect.min + vec2(MARGIN, 14.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.0),
        theme::TEXT_DIM,
    );

    let origin = canvas.rect.min + vec2(MARGIN, MARGIN + 18.0);
    let rects: Vec<Rect> = (0..nodes.len())
        .map(|index| node_rect(origin, index, columns))
        .collect();
    let pulse = pulse(ui);

    for (index, pair) in rects.windows(2).enumerate() {
        let target_state = nodes[index + 1].state;
        draw_edge(
            &painter,
            pair[0],
            pair[1],
            edge_color(nodes[index].state, target_state),
        );
    }

    let mut clicked = None;
    for (index, (node, rect)) in nodes.iter().zip(&rects).enumerate() {
        let id = ui.scope_id().with(("flow-node", index));
        let response = ui.interact(*rect, id, Sense::click());
        let is_selected = selected == Some(node.step_id.as_str());
        draw_node(
            &painter,
            node,
            *rect,
            is_selected,
            response.hovered(),
            pulse,
        );
        let summary = &playbook.steps[index].summary;
        let response = response.on_hover_text(hover_text(node, summary));
        if response.clicked() {
            clicked = Some(node.step_id.clone());
        }
    }
    if nodes.iter().any(|node| animated(node.state)) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(40));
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

fn pulse(ui: &Ui) -> f32 {
    let time = ui.input(|input| input.time) as f32;
    (time * 3.0).sin() * 0.5 + 0.5
}

fn animated(state: NodeState) -> bool {
    matches!(state, NodeState::Active | NodeState::NeedsYou)
}

fn edge_color(from: NodeState, to: NodeState) -> Color32 {
    match (from, to) {
        (NodeState::Done, NodeState::Done) => theme::GREEN.gamma_multiply(0.7),
        (NodeState::Done, next) => theme::node_color(next),
        _ => theme::EDGE,
    }
}

fn draw_edge(painter: &egui::Painter, from: Rect, to: Rect, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let same_row = (from.center().y - to.center().y).abs() < 1.0;
    let (start, end) = if !same_row {
        (from.center_bottom(), to.center_top())
    } else if to.center().x > from.center().x {
        (from.right_center(), to.left_center())
    } else {
        (from.left_center(), to.right_center())
    };
    painter.arrow(start, end - start, stroke);
}

fn draw_node(
    painter: &egui::Painter,
    node: &FlowNode,
    rect: Rect,
    selected: bool,
    hovered: bool,
    pulse: f32,
) {
    let color = theme::node_color(node.state);
    let radius = corner_radius(node.kind);
    if animated(node.state) {
        let glow = rect.expand(3.0 + pulse * 4.0);
        let alpha = (60.0 + pulse * 80.0) as u8;
        painter.rect_filled(glow, radius, color.gamma_multiply_u8(alpha));
    }
    let fill = if hovered {
        theme::NODE_BG.gamma_multiply(1.4)
    } else {
        theme::NODE_BG
    };
    let border = if selected {
        Stroke::new(2.5, theme::SELECTED)
    } else {
        Stroke::new(2.0, color)
    };
    painter.rect(rect, radius, fill, border, StrokeKind::Inside);
    if node.kind == StepKind::Check {
        painter.rect_stroke(
            rect.shrink(5.0),
            radius,
            Stroke::new(1.0, color),
            StrokeKind::Inside,
        );
    }
    let band = Rect::from_min_size(rect.min, vec2(6.0, rect.height()));
    painter.rect_filled(
        band,
        CornerRadius {
            nw: radius.nw,
            sw: radius.sw,
            ne: 0,
            se: 0,
        },
        color,
    );
    draw_node_text(painter, node, rect, color);
}

fn draw_node_text(painter: &egui::Painter, node: &FlowNode, rect: Rect, color: Color32) {
    let left = rect.min.x + 16.0;
    painter.text(
        pos2(left, rect.min.y + 20.0),
        Align2::LEFT_CENTER,
        format!("{}  {}", theme::step_icon(node.kind), node.title),
        FontId::proportional(14.5),
        Color32::from_gray(235),
    );
    painter.text(
        pos2(left, rect.min.y + 46.0),
        Align2::LEFT_CENTER,
        theme::node_state_name(node.state),
        FontId::proportional(12.0),
        color,
    );
    if !node.events.is_empty() {
        painter.text(
            pos2(rect.max.x - 10.0, rect.min.y + 46.0),
            Align2::RIGHT_CENTER,
            format!("{} events", node.events.len()),
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
    }
}

fn corner_radius(kind: StepKind) -> CornerRadius {
    match kind {
        StepKind::Ask => CornerRadius::same(30),
        StepKind::Gate => CornerRadius::same(2),
        _ => CornerRadius::same(10),
    }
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
