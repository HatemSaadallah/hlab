//! The workflow drawn as tiles and arrows: where each tile sits on the canvas (the
//! automatic layout, or where the researcher dragged it), its status, and which arrows
//! lead into work that can run now.

use std::collections::{BTreeMap, HashMap};

use rlab_app::graph::{CustomPositions, SubstepStatus, layout};
use rlab_core::project::plan::Proposal;
use serde::Serialize;

use super::status::SubstepState;

pub const TILE_WIDTH: f32 = 208.;
pub const TILE_HEIGHT: f32 = 80.;
const COLUMN_GAP: f32 = 64.;
const ROW_GAP: f32 = 18.;
/// Tiles keep this far from the canvas's top and left edges.
pub const PADDING: f32 = 20.;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowGraph {
    pub width: f64,
    pub height: f64,
    pub tile_width: f64,
    pub tile_height: f64,
    /// The smallest x and y a dragged tile may take.
    pub padding: f64,
    pub tiles: Vec<GraphTile>,
    pub edges: Vec<GraphEdge>,
    /// Major steps in plan order, for the legend.
    pub majors: Vec<GraphMajor>,
    /// Whether any tile was moved by hand, so "Reset layout" has something to do.
    pub custom_layout: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GraphTile {
    pub substep_id: String,
    /// The task card behind it, once the workflow is approved.
    pub card_id: Option<String>,
    pub title: String,
    /// Its major step's plan order, which picks the stripe colour.
    pub major: u32,
    pub x: f64,
    pub y: f64,
    /// `None` while the workflow is only proposed.
    pub status: Option<SubstepState>,
    pub status_label: Option<String>,
    pub selected: bool,
}

/// An arrow from a prerequisite to the substep that waits on it.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    /// The substep it leads to can run now, or is running.
    pub live: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GraphMajor {
    pub index: u32,
    pub title: String,
}

/// What the graph shows for one workflow.
pub struct GraphInput<'a> {
    pub proposal: &'a Proposal,
    pub statuses: &'a HashMap<String, SubstepStatus>,
    /// Substep id → task card id.
    pub tasks: &'a BTreeMap<String, String>,
    pub positions: &'a CustomPositions,
    pub selected: Option<&'a str>,
}

pub fn graph_of(input: &GraphInput) -> WorkflowGraph {
    let placed = layout(input.proposal);
    let tiles: Vec<GraphTile> = placed
        .nodes
        .iter()
        .filter_map(|node| {
            let substep = input.proposal.substep(&node.substep)?;
            let [x, y] = input
                .positions
                .get(&node.substep)
                .copied()
                .unwrap_or_else(|| origin(node.column, node.row));
            let status = input.statuses.get(&node.substep).copied();
            Some(GraphTile {
                substep_id: node.substep.clone(),
                card_id: input.tasks.get(&node.substep).cloned(),
                title: substep.title.clone(),
                major: node.major as u32,
                x: f64::from(x),
                y: f64::from(y),
                status: status.map(SubstepState::from),
                status_label: status.map(|status| status.label().to_string()),
                selected: input.selected == Some(node.substep.as_str()),
            })
        })
        .collect();
    let edges = placed
        .edges
        .iter()
        .map(|&(source, target)| {
            let to = &placed.nodes[target].substep;
            GraphEdge {
                from: placed.nodes[source].substep.clone(),
                to: to.clone(),
                live: leads_to_live_work(input.statuses.get(to).copied()),
            }
        })
        .collect();
    let (width, height) = canvas_size(&tiles);
    WorkflowGraph {
        width,
        height,
        tile_width: f64::from(TILE_WIDTH),
        tile_height: f64::from(TILE_HEIGHT),
        padding: f64::from(PADDING),
        tiles,
        edges,
        majors: majors_of(input.proposal),
        custom_layout: !input.positions.is_empty(),
    }
}

/// Arrows into a substep that is working, ready, or waiting on the researcher stand out.
fn leads_to_live_work(status: Option<SubstepStatus>) -> bool {
    matches!(
        status,
        Some(SubstepStatus::Working | SubstepStatus::Ready | SubstepStatus::NeedsYou)
    )
}

fn origin(column: usize, row: usize) -> [f32; 2] {
    [
        PADDING + column as f32 * (TILE_WIDTH + COLUMN_GAP),
        PADDING + row as f32 * (TILE_HEIGHT + ROW_GAP),
    ]
}

fn canvas_size(tiles: &[GraphTile]) -> (f64, f64) {
    let pad = f64::from(PADDING);
    tiles.iter().fold(
        (
            f64::from(TILE_WIDTH) + 2. * pad,
            f64::from(TILE_HEIGHT) + 2. * pad,
        ),
        |(width, height), tile| {
            (
                width.max(tile.x + f64::from(TILE_WIDTH) + pad),
                height.max(tile.y + f64::from(TILE_HEIGHT) + pad),
            )
        },
    )
}

fn majors_of(proposal: &Proposal) -> Vec<GraphMajor> {
    proposal
        .major_steps
        .iter()
        .enumerate()
        .map(|(index, major)| GraphMajor {
            index: index as u32,
            title: major.title.clone(),
        })
        .collect()
}

/// Where a dragged tile lands: never past the canvas's top or left padding.
pub fn dropped_at(x: f64, y: f64) -> [f32; 2] {
    let clamp = |value: f64| (value as f32).max(PADDING);
    [clamp(x), clamp(y)]
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    fn graph(positions: &CustomPositions, selected: Option<&str>) -> WorkflowGraph {
        let dir = tempfile::tempdir().unwrap();
        let manifest = fixture::workflow(dir.path());
        let statuses = HashMap::from([
            ("data".to_string(), SubstepStatus::Working),
            ("env".to_string(), SubstepStatus::Done),
            ("train".to_string(), SubstepStatus::Waiting),
        ]);
        graph_of(&GraphInput {
            proposal: &manifest.proposal,
            statuses: &statuses,
            tasks: &manifest.tasks,
            positions,
            selected,
        })
    }

    fn tile<'a>(graph: &'a WorkflowGraph, id: &str) -> &'a GraphTile {
        graph
            .tiles
            .iter()
            .find(|tile| tile.substep_id == id)
            .unwrap()
    }

    #[test]
    fn tiles_follow_the_layout_left_to_right() {
        let graph = graph(&CustomPositions::new(), Some("train"));
        assert_eq!(tile(&graph, "data").x, f64::from(PADDING));
        assert!(tile(&graph, "train").x > tile(&graph, "data").x);
        assert!(tile(&graph, "train").selected);
        assert!(!graph.custom_layout);
        assert_eq!(tile(&graph, "data").status, Some(SubstepState::Working));
        assert_eq!(tile(&graph, "data").major, 0);
        assert_eq!(tile(&graph, "train").major, 1);
        assert!(tile(&graph, "train").card_id.is_some());
        assert_eq!(graph.majors.len(), 2);
    }

    #[test]
    fn a_dragged_tile_keeps_its_place_and_grows_the_canvas() {
        let positions = CustomPositions::from([("data".to_string(), [900.0, 400.0])]);
        let graph = graph(&positions, None);
        assert_eq!(
            (tile(&graph, "data").x, tile(&graph, "data").y),
            (900.0, 400.0)
        );
        assert!(graph.custom_layout);
        assert_eq!(graph.width, 900.0 + f64::from(TILE_WIDTH + PADDING));
        assert_eq!(graph.height, 400.0 + f64::from(TILE_HEIGHT + PADDING));
    }

    #[test]
    fn only_arrows_into_work_that_can_run_are_live() {
        let graph = graph(&CustomPositions::new(), None);
        assert_eq!(graph.edges.len(), 2);
        assert!(
            graph
                .edges
                .iter()
                .all(|edge| edge.to == "train" && !edge.live)
        );
        assert!(leads_to_live_work(Some(SubstepStatus::Ready)));
        assert!(!leads_to_live_work(None));
    }

    #[test]
    fn a_tile_cannot_be_dropped_past_the_padding() {
        assert_eq!(dropped_at(-50.0, 300.0), [PADDING, 300.0]);
    }
}
