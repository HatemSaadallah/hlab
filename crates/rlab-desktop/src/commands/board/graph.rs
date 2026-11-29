//! The workflow drawn as tiles and arrows: where each tile sits on the canvas (the
//! automatic layout, or where the researcher dragged it), its status, and which arrows
//! lead into work that can run now.

use std::collections::{BTreeMap, HashMap};

use rlab_app::graph::{CustomPositions, SubstepStatus, layout};
use rlab_core::project::plan::Proposal;
use serde::Serialize;

use super::status::SubstepState;

pub const TILE_WIDTH: u32 = 208;
pub const TILE_HEIGHT: u32 = 80;
const COLUMN_GAP: u32 = 64;
const ROW_GAP: u32 = 18;
/// Tiles keep this far from the canvas's top and left edges.
pub const PADDING: u32 = 20;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowGraph {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    /// The smallest x and y a dragged tile may take.
    pub padding: u32,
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
    pub x: u32,
    pub y: u32,
    /// `None` while the workflow is only proposed.
    pub status: Option<SubstepState>,
    pub status_label: Option<String>,
    pub selected: bool,
    /// Its own ETA; `None` once finished or while the workflow is only proposed.
    pub eta: Option<super::eta::StepEta>,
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
    /// Each unfinished substep's own ETA.
    pub etas: &'a HashMap<String, super::eta::StepEta>,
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
                .map(|&position| pixels(position))
                .unwrap_or_else(|| origin(node.column, node.row));
            let status = input.statuses.get(&node.substep).copied();
            Some(GraphTile {
                substep_id: node.substep.clone(),
                card_id: input.tasks.get(&node.substep).cloned(),
                title: substep.title.clone(),
                major: node.major as u32,
                x,
                y,
                status: status.map(SubstepState::from),
                status_label: status.map(|status| status.label().to_string()),
                selected: input.selected == Some(node.substep.as_str()),
                eta: input.etas.get(&node.substep).cloned(),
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
        tile_width: TILE_WIDTH,
        tile_height: TILE_HEIGHT,
        padding: PADDING,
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

fn origin(column: usize, row: usize) -> [u32; 2] {
    [
        PADDING + column as u32 * (TILE_WIDTH + COLUMN_GAP),
        PADDING + row as u32 * (TILE_HEIGHT + ROW_GAP),
    ]
}

/// A saved position in whole pixels, kept on the canvas even if the file was edited by hand.
fn pixels([x, y]: [f32; 2]) -> [u32; 2] {
    let whole = |value: f32| value.round().clamp(PADDING as f32, 1_000_000.) as u32;
    [whole(x), whole(y)]
}

fn canvas_size(tiles: &[GraphTile]) -> (u32, u32) {
    tiles.iter().fold(
        (TILE_WIDTH + 2 * PADDING, TILE_HEIGHT + 2 * PADDING),
        |(width, height), tile| {
            (
                width.max(tile.x + TILE_WIDTH + PADDING),
                height.max(tile.y + TILE_HEIGHT + PADDING),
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
    let clamp = |value: f64| (value as f32).max(PADDING as f32);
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
            etas: &HashMap::new(),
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
        assert_eq!(tile(&graph, "data").x, PADDING);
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
        assert_eq!((tile(&graph, "data").x, tile(&graph, "data").y), (900, 400));
        assert!(graph.custom_layout);
        assert_eq!(graph.width, 900 + TILE_WIDTH + PADDING);
        assert_eq!(graph.height, 400 + TILE_HEIGHT + PADDING);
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
        assert_eq!(dropped_at(-50.0, 300.0), [PADDING as f32, 300.0]);
        assert_eq!(pixels([-5.0, 33.6]), [PADDING, 34]);
    }
}
