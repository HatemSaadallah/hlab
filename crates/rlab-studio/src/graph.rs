//! The workflow drawn as a graph: one node per substep, arrows from prerequisites to
//! the substeps that wait on them, a colour per major step, and free 2D tile dragging
//! persisted per project.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::button::*;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::graph::{
    CustomPositions, GraphLayout, SubstepStatus, clear_positions, layout, load_positions,
    save_positions,
};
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

/// Scroll position, drag-to-pan, and draggable tile state of the graph.
#[derive(Default)]
pub struct GraphView {
    pub scroll: ScrollHandle,
    pan: Option<Pan>,
    drag_node: Option<NodeDrag>,
    suppress_click: bool,
    positions: CustomPositions,
    loaded_root: Option<PathBuf>,
}

struct Pan {
    start: Point<Pixels>,
    offset: Point<Pixels>,
    moved: bool,
}

struct NodeDrag {
    substep: String,
    start_mouse: Point<Pixels>,
    start_pos: [f32; 2],
    moved: bool,
}

impl GraphView {
    /// Load saved custom tile positions whenever the open project changes.
    pub fn sync_root(&mut self, root: &Path) {
        if self.loaded_root.as_deref() == Some(root) {
            return;
        }
        self.loaded_root = Some(root.to_path_buf());
        self.positions = load_positions(root);
        self.drag_node = None;
        self.pan = None;
        self.suppress_click = false;
    }

    fn position_of(&self, substep: &str, column: usize, row: usize) -> Point<Pixels> {
        if let Some(&[x, y]) = self.positions.get(substep) {
            point(px(x), px(y))
        } else {
            origin(column, row)
        }
    }

    fn start_pan(&mut self, position: Point<Pixels>) {
        self.suppress_click = false;
        self.pan = Some(Pan {
            start: position,
            offset: self.scroll.offset(),
            moved: false,
        });
    }

    fn start_node_drag(&mut self, substep: String, mouse: Point<Pixels>, tile_origin: [f32; 2]) {
        self.suppress_click = false;
        self.pan = None;
        self.drag_node = Some(NodeDrag {
            substep,
            start_mouse: mouse,
            start_pos: tile_origin,
            moved: false,
        });
    }

    /// Drag the grabbed tile in 2D canvas space. Returns whether it moved.
    fn drag_node_to(&mut self, event: &MouseMoveEvent) -> bool {
        let Some(drag) = &mut self.drag_node else {
            return false;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag_node = None;
            return false;
        }
        let delta = event.position - drag.start_mouse;
        if delta.x.abs() + delta.y.abs() > px(DRAG_THRESHOLD) {
            drag.moved = true;
            self.suppress_click = true;
        }
        if !drag.moved {
            return false;
        }
        let x = (drag.start_pos[0] + f32::from(delta.x)).max(PADDING);
        let y = (drag.start_pos[1] + f32::from(delta.y)).max(PADDING);
        self.positions.insert(drag.substep.clone(), [x, y]);
        true
    }

    fn finish_drag(&mut self, root: &Path) -> bool {
        let mut changed = false;
        if let Some(drag) = self.drag_node.take()
            && drag.moved
        {
            self.suppress_click = true;
            let _ = save_positions(root, &self.positions);
            changed = true;
        }
        if let Some(pan) = self.pan.take()
            && pan.moved
        {
            self.suppress_click = true;
            changed = true;
        }
        changed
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
            self.suppress_click = true;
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

    fn reset_layout(&mut self, root: &Path) {
        self.positions.clear();
        self.drag_node = None;
        let _ = clear_positions(root);
    }

    fn is_dragging(&self) -> bool {
        self.pan.as_ref().is_some_and(|pan| pan.moved)
            || self.drag_node.as_ref().is_some_and(|drag| drag.moved)
    }

    fn dragging_substep(&self) -> Option<&str> {
        self.drag_node
            .as_ref()
            .filter(|drag| drag.moved)
            .map(|drag| drag.substep.as_str())
    }

    fn take_suppressed_click(&mut self) -> bool {
        std::mem::take(&mut self.suppress_click)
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
        let mut resolved: BTreeMap<String, Point<Pixels>> = BTreeMap::new();
        let mut width =
            PADDING * 2. + graph.columns as f32 * (NODE_WIDTH + COLUMN_GAP) - COLUMN_GAP;
        let mut height = PADDING * 2. + graph.rows as f32 * (NODE_HEIGHT + ROW_GAP) - ROW_GAP;
        for node in &graph.nodes {
            let pos = self
                .graph_view
                .position_of(&node.substep, node.column, node.row);
            width = width.max(f32::from(pos.x) + NODE_WIDTH + PADDING);
            height = height.max(f32::from(pos.y) + NODE_HEIGHT + PADDING);
            resolved.insert(node.substep.clone(), pos);
        }

        let mut canvas_area = div()
            .relative()
            .w(px(width.max(NODE_WIDTH)))
            .h(px(height.max(NODE_HEIGHT)))
            .child(edges(&graph, &resolved, &look, proposal, cx));
        for node in &graph.nodes {
            let Some(substep) = proposal.substep(&node.substep) else {
                continue;
            };
            let position = resolved[&node.substep];
            let node_look = look(&node.substep);
            let is_being_dragged =
                self.graph_view.dragging_substep() == Some(node.substep.as_str());
            canvas_area = canvas_area.child(
                self.node(
                    &node.substep,
                    &substep.title,
                    node.major,
                    position,
                    node_look,
                    is_being_dragged,
                    on_click.clone(),
                    cx,
                )
                .absolute()
                .left(position.x)
                .top(position.y),
            );
        }

        let has_custom = !self.graph_view.positions.is_empty();
        let mut top_row = div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(legend(proposal, cx));
        let mut controls = div().h_flex().items_center().gap_2().child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Drag tiles to arrange"),
        );
        if has_custom {
            controls = controls.child(
                Button::new("graph-reset-layout")
                    .small()
                    .ghost()
                    .label("Reset layout")
                    .on_click(cx.listener(|studio, _, _, cx| {
                        let root = studio.workspace.root.clone();
                        studio.graph_view.reset_layout(&root);
                        cx.notify();
                    })),
            );
        }
        top_row = top_row.child(controls);

        div().v_flex().gap_2().child(top_row).child(
            div()
                .id(SharedString::from(id.to_string()))
                .max_h(px(GRAPH_MAX_HEIGHT))
                .overflow_scroll()
                .track_scroll(&self.graph_view.scroll)
                .rounded_lg()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .cursor(if self.graph_view.is_dragging() {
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
                    if studio.graph_view.drag_node_to(event) || studio.graph_view.pan_to(event) {
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|studio, _, _, cx| {
                        let root = studio.workspace.root.clone();
                        if studio.graph_view.finish_drag(&root) {
                            cx.notify();
                        }
                    }),
                )
                .child(canvas_area),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn node(
        &self,
        substep: &str,
        title: &str,
        major: usize,
        position: Point<Pixels>,
        look: NodeLook,
        dragging: bool,
        on_click: OnNodeClick,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let accent = look
            .status
            .map_or(theme.border, |status| status_color(status, cx));
        let border = if dragging {
            theme.primary
        } else if look.selected {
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
        let drag_id = substep.to_string();
        let click_id = substep.to_string();
        let tile_origin = [f32::from(position.x), f32::from(position.y)];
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
            .cursor(if dragging {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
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
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |studio, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    studio
                        .graph_view
                        .start_node_drag(drag_id.clone(), event.position, tile_origin);
                }),
            )
            .on_click(cx.listener(move |studio, _, window, cx| {
                if studio.graph_view.take_suppressed_click() {
                    return;
                }
                on_click(studio, &click_id, window, cx);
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
    positions: &BTreeMap<String, Point<Pixels>>,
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
            let from_pos = positions
                .get(&from.substep)
                .copied()
                .unwrap_or_else(|| origin(from.column, from.row));
            let to_pos = positions
                .get(&to.substep)
                .copied()
                .unwrap_or_else(|| origin(to.column, to.row));
            let start = from_pos + point(px(NODE_WIDTH), px(NODE_HEIGHT / 2.));
            let end = to_pos + point(px(0.), px(NODE_HEIGHT / 2.));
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
                let dx = (f32::from(end.x) - f32::from(start.x)).abs();
                let bend = px((dx * 0.5).max(COLUMN_GAP / 2.));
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
