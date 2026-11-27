//! The workflow drawn as a graph: one node per substep, arrows from prerequisites to
//! the substeps that wait on them, and a colour per major step.

use std::rc::Rc;

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::graph::{GraphLayout, SubstepStatus, layout};
use rlab_core::project::plan::Proposal;

use crate::Studio;

const NODE_WIDTH: f32 = 200.;
const NODE_HEIGHT: f32 = 78.;
const COLUMN_GAP: f32 = 52.;
const ROW_GAP: f32 = 16.;
const PADDING: f32 = 20.;

/// Taller graphs scroll, and can be dragged, inside this height.
const GRAPH_MAX_HEIGHT: f32 = 460.;
/// Moving less than this between press and release is a click, not a drag.
const DRAG_THRESHOLD: f32 = 4.;

/// Scroll position and drag-to-pan state of the graph.
#[derive(Default)]
pub struct GraphView {
    pub scroll: ScrollHandle,
    pan: Option<Pan>,
}

struct Pan {
    start: Point<Pixels>,
    offset: Point<Pixels>,
    moved: bool,
}

impl GraphView {
    fn start_pan(&mut self, position: Point<Pixels>) {
        self.pan = Some(Pan {
            start: position,
            offset: self.scroll.offset(),
            moved: false,
        });
    }

    /// Follow the pointer while the button is held. Returns whether the view moved.
    fn pan_to(&mut self, event: &MouseMoveEvent) -> bool {
        let Some(pan) = &mut self.pan else {
            return false;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.pan = None;
            return false;
        }
        let delta = event.position - pan.start;
        if delta.x.abs() + delta.y.abs() > px(DRAG_THRESHOLD) {
            pan.moved = true;
        }
        if !pan.moved {
            return false;
        }
        // Offsets grow negative as the content scrolls; keep them inside the content.
        let max = self.scroll.max_offset();
        let wanted = pan.offset + delta;
        self.scroll.set_offset(point(
            wanted.x.clamp(-max.x, px(0.)),
            wanted.y.clamp(-max.y, px(0.)),
        ));
        true
    }

    /// Whether the current press turned into a drag, so it must not count as a click.
    fn dragged(&self) -> bool {
        self.pan.as_ref().is_some_and(|pan| pan.moved)
    }
}

/// Hues for major steps, in plan order.
const MAJOR_HUES: [f32; 8] = [0.53, 0.08, 0.76, 0.36, 0.94, 0.15, 0.62, 0.45];

pub fn major_color(index: usize) -> Hsla {
    hsla(MAJOR_HUES[index % MAJOR_HUES.len()], 0.55, 0.6, 1.)
}

/// How one node looks.
#[derive(Clone, Copy)]
pub struct NodeLook {
    /// `None` while the workflow is only proposed.
    pub status: Option<SubstepStatus>,
    pub selected: bool,
}

/// Called with the substep id of a clicked node.
pub type OnNodeClick = Rc<dyn Fn(&mut Studio, &str, &mut Window, &mut Context<Studio>)>;

fn origin(column: usize, row: usize) -> Point<Pixels> {
    point(
        px(PADDING + column as f32 * (NODE_WIDTH + COLUMN_GAP)),
        px(PADDING + row as f32 * (NODE_HEIGHT + ROW_GAP)),
    )
}

fn status_color(status: SubstepStatus, cx: &App) -> Hsla {
    let theme = cx.theme();
    match status {
        SubstepStatus::Done => theme.success,
        SubstepStatus::Working => theme.primary,
        SubstepStatus::NeedsYou | SubstepStatus::Paused => theme.warning,
        SubstepStatus::Checking => theme.info,
        SubstepStatus::Blocked => theme.danger,
        SubstepStatus::Ready | SubstepStatus::Queued => theme.foreground,
        SubstepStatus::Waiting | SubstepStatus::Abandoned => theme.muted_foreground,
    }
}

impl Studio {
    /// The graph of `proposal`. `look` gives each substep's status and selection.
    pub fn workflow_graph(
        &self,
        id: &str,
        proposal: &Proposal,
        look: impl Fn(&str) -> NodeLook,
        on_click: OnNodeClick,
        cx: &mut Context<Self>,
    ) -> Div {
        let graph = layout(proposal);
        let width = PADDING * 2. + graph.columns as f32 * (NODE_WIDTH + COLUMN_GAP) - COLUMN_GAP;
        let height = PADDING * 2. + graph.rows as f32 * (NODE_HEIGHT + ROW_GAP) - ROW_GAP;
        let mut canvas_area = div()
            .relative()
            .w(px(width.max(NODE_WIDTH)))
            .h(px(height.max(NODE_HEIGHT)))
            .child(edges(&graph, &look, proposal, cx));
        for node in &graph.nodes {
            let Some(substep) = proposal.substep(&node.substep) else {
                continue;
            };
            let position = origin(node.column, node.row);
            let node_look = look(&node.substep);
            canvas_area = canvas_area.child(
                self.node(
                    &node.substep,
                    &substep.title,
                    node.major,
                    node_look,
                    on_click.clone(),
                    cx,
                )
                .absolute()
                .left(position.x)
                .top(position.y),
            );
        }
        div().v_flex().gap_2().child(legend(proposal, cx)).child(
            div()
                .id(SharedString::from(id.to_string()))
                .max_h(px(GRAPH_MAX_HEIGHT))
                .overflow_scroll()
                .track_scroll(&self.graph_view.scroll)
                .rounded_lg()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .cursor(if self.graph_view.dragged() {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|studio, event: &MouseDownEvent, _, _| {
                        studio.graph_view.start_pan(event.position);
                    }),
                )
                .on_mouse_move(cx.listener(|studio, event: &MouseMoveEvent, _, cx| {
                    if studio.graph_view.pan_to(event) {
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|studio, _, _, cx| {
                        studio.graph_view.pan = None;
                        cx.notify();
                    }),
                )
                .child(canvas_area),
        )
    }

    fn node(
        &self,
        substep: &str,
        title: &str,
        major: usize,
        look: NodeLook,
        on_click: OnNodeClick,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let accent = look
            .status
            .map_or(theme.border, |status| status_color(status, cx));
        let border = if look.selected {
            theme.warning
        } else {
            accent.opacity(0.7)
        };
        let mut status_row = div().h_flex().gap_1().items_center().text_xs();
        if let Some(status) = look.status {
            if status == SubstepStatus::Working {
                status_row = status_row.child(Spinner::new().color(accent).xsmall());
            }
            status_row = status_row.text_color(accent).child(status.label());
        }
        let id = substep.to_string();
        div()
            .id(SharedString::from(format!("node-{substep}")))
            .w(px(NODE_WIDTH))
            .h(px(NODE_HEIGHT))
            .h_flex()
            .rounded_lg()
            .overflow_hidden()
            .border_1()
            .border_color(border)
            .bg(if look.selected {
                theme.background.blend(theme.warning.opacity(0.14))
            } else {
                theme.secondary
            })
            .cursor_pointer()
            .hover(|style| style.border_color(theme.primary))
            .child(div().w(px(5.)).h_full().bg(major_color(major)))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_w_0()
                    .justify_between()
                    .p_2()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .line_clamp(2)
                            .child(title.to_string()),
                    )
                    .child(status_row),
            )
            .on_click(cx.listener(move |studio, _, window, cx| {
                if studio.graph_view.dragged() {
                    return;
                }
                on_click(studio, &id, window, cx);
                cx.notify();
            }))
    }
}

/// Major steps and their colours.
fn legend(proposal: &Proposal, cx: &App) -> Div {
    let mut legend = div().h_flex().flex_wrap().gap_3();
    for (index, major) in proposal.major_steps.iter().enumerate() {
        legend = legend.child(
            div()
                .h_flex()
                .gap_1()
                .items_center()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(div().size(px(9.)).rounded_sm().bg(major_color(index)))
                .child(major.title.clone()),
        );
    }
    legend
}

/// Arrows from each prerequisite to the substep that waits on it. An arrow into a
/// substep that can run now is drawn in the accent colour.
fn edges(
    graph: &GraphLayout,
    look: &impl Fn(&str) -> NodeLook,
    proposal: &Proposal,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let lines: Vec<(Point<Pixels>, Point<Pixels>, Hsla)> = graph
        .edges
        .iter()
        .filter(|(source, target)| {
            proposal.substep(&graph.nodes[*source].substep).is_some()
                && proposal.substep(&graph.nodes[*target].substep).is_some()
        })
        .map(|(source, target)| {
            let from = &graph.nodes[*source];
            let to = &graph.nodes[*target];
            let start = origin(from.column, from.row) + point(px(NODE_WIDTH), px(NODE_HEIGHT / 2.));
            let end = origin(to.column, to.row) + point(px(0.), px(NODE_HEIGHT / 2.));
            let live = matches!(
                look(&to.substep).status,
                Some(SubstepStatus::Working | SubstepStatus::Ready | SubstepStatus::NeedsYou)
            );
            let color = if live {
                theme.primary
            } else {
                theme.muted_foreground.opacity(0.55)
            };
            (start, end, color)
        })
        .collect();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            for (start, end, color) in lines {
                let start = bounds.origin + start;
                let end = bounds.origin + end;
                let bend = px(COLUMN_GAP / 2.);
                let mut curve = PathBuilder::stroke(px(1.5));
                curve.move_to(start);
                curve.cubic_bezier_to(
                    end - point(px(6.), px(0.)),
                    start + point(bend, px(0.)),
                    end - point(bend, px(0.)),
                );
                if let Ok(path) = curve.build() {
                    window.paint_path(path, color);
                }
                let mut head = PathBuilder::fill();
                head.move_to(end);
                head.line_to(end - point(px(7.), px(4.)));
                head.line_to(end - point(px(7.), px(-4.)));
                head.close();
                if let Ok(path) = head.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}
