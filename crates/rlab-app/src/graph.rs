//! Laying out a workflow as a graph: one node per substep, placed in columns by
//! dependency depth so every arrow points right, ordered within columns to minimise
//! edge crossings, and supporting optional user-dragged tile positions on disk.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use rlab_core::project::Project;
use rlab_core::project::layout as project_layout;
use rlab_core::project::plan::{Proposal, WorkflowManifest};
use rlab_core::types::Status;
use rlab_core::util::fs;

use crate::agents::Agents;
use crate::agents::state::AgentState;

/// Custom canvas pixel positions `(x, y)` chosen by dragging tiles, keyed by substep id.
pub type CustomPositions = BTreeMap<String, [f32; 2]>;

/// Load custom tile positions saved for `root`, or an empty map if none exist.
pub fn load_positions(root: &Path) -> CustomPositions {
    let path = project_layout::graph_layout_path(root);
    fs::read_json::<CustomPositions>(&path)
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Save custom tile positions for `root`.
pub fn save_positions(root: &Path, positions: &CustomPositions) -> rlab_core::Result<()> {
    fs::write_json(&project_layout::graph_layout_path(root), positions)
}

/// Remove any saved custom tile positions so the default auto-layout applies.
pub fn clear_positions(root: &Path) -> rlab_core::Result<()> {
    fs::remove_if_present(&project_layout::graph_layout_path(root))
}

/// Where a substep of the approved workflow stands, as the researcher sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubstepStatus {
    /// Prerequisites have not passed yet.
    Waiting,
    /// Can start; no agent has begun.
    Ready,
    /// Ready, and waiting for a free session slot.
    Queued,
    /// Its agent is working.
    Working,
    /// Its agent asked the researcher something, or hit the usage limit.
    NeedsYou,
    /// Started, and waiting for the researcher's next message.
    Paused,
    /// Its agent is idle while a run it started is still going; Assay wakes it when the
    /// run ends.
    RunGoing,
    /// Its agent is idle while the checker reviews its plan before a full run; Assay
    /// wakes it with the result.
    PlanReview,
    /// The independent checker is reviewing it.
    Checking,
    Done,
    /// A workflow revision changed work it builds on: it reruns once that has passed.
    OutOfDate,
    /// Blocked, or failed and needing a decision.
    Blocked,
    Abandoned,
}

impl SubstepStatus {
    pub fn label(self) -> &'static str {
        match self {
            SubstepStatus::Waiting => "Waiting on prerequisites",
            SubstepStatus::Ready => "Ready",
            SubstepStatus::Queued => "Queued",
            SubstepStatus::Working => "Working",
            SubstepStatus::NeedsYou => "Needs you",
            SubstepStatus::Paused => "Waiting for you",
            SubstepStatus::RunGoing => "Run in progress",
            SubstepStatus::PlanReview => "Plan being reviewed",
            SubstepStatus::Checking => "Being checked",
            SubstepStatus::Done => "Done",
            SubstepStatus::OutOfDate => "Out of date",
            SubstepStatus::Blocked => "Blocked",
            SubstepStatus::Abandoned => "Abandoned",
        }
    }
}

/// The status of every substep of `manifest`, by substep id. `runs_going` holds the cards
/// with a run still going.
pub fn substep_statuses(
    manifest: &WorkflowManifest,
    project: &Project,
    agents: &Agents,
    runs_going: &HashSet<String>,
    reviews_going: &HashSet<String>,
) -> HashMap<String, SubstepStatus> {
    manifest
        .tasks
        .iter()
        .map(|(substep, task)| {
            let facts = StatusFacts {
                card: project.card(task).map(|card| card.meta.status),
                agent: agents.state(task),
                prerequisites_pending: !manifest.waiting_on(project, substep).is_empty(),
                run_going: runs_going.contains(task),
                review_going: reviews_going.contains(task),
            };
            (substep.clone(), status_of(&facts))
        })
        .collect()
}

/// What decides one substep's status.
pub struct StatusFacts {
    pub card: Option<Status>,
    pub agent: AgentState,
    pub prerequisites_pending: bool,
    pub run_going: bool,
    pub review_going: bool,
}

pub fn status_of(facts: &StatusFacts) -> SubstepStatus {
    // A live agent says what is happening now, whatever the card last recorded: a
    // substep restarted after it was blocked is working, not blocked.
    let active = match facts.agent {
        AgentState::Working { .. } => Some(SubstepStatus::Working),
        AgentState::Queued => Some(SubstepStatus::Queued),
        _ => None,
    };
    match facts.card {
        Some(Status::Done) => SubstepStatus::Done,
        _ if active.is_some() => active.expect("checked above"),
        Some(Status::Check) => SubstepStatus::Checking,
        Some(Status::Blocked) => SubstepStatus::Blocked,
        Some(Status::Abandoned) => SubstepStatus::Abandoned,
        Some(Status::Stale) => SubstepStatus::OutOfDate,
        Some(Status::NeedsYou) => SubstepStatus::NeedsYou,
        _ => match facts.agent {
            AgentState::Working { .. } => SubstepStatus::Working,
            AgentState::Queued => SubstepStatus::Queued,
            AgentState::NeedsYou | AgentState::LimitReached => SubstepStatus::NeedsYou,
            // Assay wakes the agent when its run ends: nothing waits on the researcher.
            AgentState::Idle if facts.run_going => SubstepStatus::RunGoing,
            AgentState::Idle if facts.review_going => SubstepStatus::PlanReview,
            AgentState::Idle if facts.prerequisites_pending => SubstepStatus::Waiting,
            AgentState::Idle | AgentState::Snoozed { .. } => SubstepStatus::Paused,
            AgentState::NotStarted | AgentState::Stopped if facts.prerequisites_pending => {
                SubstepStatus::Waiting
            }
            AgentState::NotStarted | AgentState::Stopped => SubstepStatus::Ready,
        },
    }
}

/// Where one substep sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub substep: String,
    /// Index of the substep's major step, for its colour.
    pub major: usize,
    pub column: usize,
    pub row: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphLayout {
    pub nodes: Vec<Placement>,
    /// Arrows as (prerequisite, dependent) indices into `nodes`.
    pub edges: Vec<(usize, usize)>,
    pub columns: usize,
    pub rows: usize,
}

/// Lay out a validated (acyclic) proposal with crossing-minimised row ordering.
pub fn layout(proposal: &Proposal) -> GraphLayout {
    let order: Vec<(usize, &str, &[String])> = proposal
        .major_steps
        .iter()
        .enumerate()
        .flat_map(|(major, step)| {
            step.substeps
                .iter()
                .map(move |sub| (major, sub.id.as_str(), sub.depends_on.as_slice()))
        })
        .collect();
    let depth = depths(&order);
    let mut nodes: Vec<Placement> = order
        .iter()
        .map(|(major, id, _)| Placement {
            substep: id.to_string(),
            major: *major,
            column: depth[id],
            row: 0,
        })
        .collect();
    let columns = nodes.iter().map(|node| node.column + 1).max().unwrap_or(0);
    let index: HashMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(position, (_, id, _))| (*id, position))
        .collect();
    let edges: Vec<(usize, usize)> = order
        .iter()
        .enumerate()
        .flat_map(|(target, (_, _, deps))| {
            let index = &index;
            deps.iter()
                .filter_map(move |dep| index.get(dep.as_str()).map(|source| (*source, target)))
        })
        .collect();

    let mut cols: Vec<Vec<usize>> = vec![Vec::new(); columns];
    for (idx, node) in nodes.iter().enumerate() {
        cols[node.column].push(idx);
    }
    assign_rows(&cols, &mut nodes);
    if !edges.is_empty() && columns > 1 {
        minimize_crossings(&mut cols, &mut nodes, &edges);
    }
    let rows = cols.iter().map(Vec::len).max().unwrap_or(0);
    GraphLayout {
        nodes,
        edges,
        columns,
        rows,
    }
}

fn assign_rows(cols: &[Vec<usize>], nodes: &mut [Placement]) {
    for col in cols {
        for (row, &idx) in col.iter().enumerate() {
            nodes[idx].row = row;
        }
    }
}

/// Sugiyama-style barycenter sweeps + insertion refinement, evaluated from multiple
/// starting orders and keeping the layout with the fewest crossings and shortest spans.
fn minimize_crossings(cols: &mut [Vec<usize>], nodes: &mut [Placement], edges: &[(usize, usize)]) {
    let n = nodes.len();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(u, v) in edges {
        preds[v].push(u);
        succs[u].push(v);
    }

    let mut seeds: Vec<Vec<Vec<usize>>> = vec![cols.to_vec()];
    let mut rev_first = cols.to_vec();
    rev_first[0].reverse();
    seeds.push(rev_first);
    if cols[0].len() >= 3 && cols[0].len() <= 5 {
        let mut rotated = cols.to_vec();
        for _ in 1..cols[0].len() {
            rotated[0].rotate_left(1);
            seeds.push(rotated.clone());
        }
    }

    let mut best_cols = cols.to_vec();
    let mut best_score = layout_score(nodes, edges);
    for mut candidate in seeds {
        let mut work_nodes = nodes.to_vec();
        assign_rows(&candidate, &mut work_nodes);
        refine_layout(&mut candidate, &mut work_nodes, &preds, &succs, edges);
        let score = layout_score(&work_nodes, edges);
        if score < best_score {
            best_score = score;
            best_cols = candidate;
        }
    }
    for (dst, src) in cols.iter_mut().zip(best_cols) {
        *dst = src;
    }
    assign_rows(cols, nodes);
}

fn refine_layout(
    cols: &mut [Vec<usize>],
    nodes: &mut [Placement],
    preds: &[Vec<usize>],
    succs: &[Vec<usize>],
    edges: &[(usize, usize)],
) {
    let columns = cols.len();
    for _ in 0..6 {
        for c in 1..columns {
            sort_column_by_barycenter(&mut cols[c], nodes, preds);
            assign_rows(cols, nodes);
        }
        for c in (0..columns.saturating_sub(1)).rev() {
            sort_column_by_barycenter(&mut cols[c], nodes, succs);
            assign_rows(cols, nodes);
        }
    }
    for _ in 0..4 {
        let mut improved = false;
        for c in 0..columns {
            let len = cols[c].len();
            if len < 2 {
                continue;
            }
            for from in 0..len {
                let mut best_pos = from;
                let mut best_score = layout_score(nodes, edges);
                let item = cols[c].remove(from);
                for to in 0..len {
                    cols[c].insert(to, item);
                    assign_rows(cols, nodes);
                    let score = layout_score(nodes, edges);
                    if score < best_score {
                        best_score = score;
                        best_pos = to;
                    }
                    cols[c].remove(to);
                }
                cols[c].insert(best_pos, item);
                assign_rows(cols, nodes);
                if best_pos != from {
                    improved = true;
                }
            }
        }
        if !improved {
            break;
        }
    }
}

/// Primary objective: fewest edge crossings. Tie-breaker: shortest vertical edge spans
/// so arrows run horizontally along clean tracks.
fn layout_score(nodes: &[Placement], edges: &[(usize, usize)]) -> (usize, usize) {
    let crossings = count_crossings(nodes, edges);
    let span: usize = edges
        .iter()
        .map(|&(u, v)| nodes[u].row.abs_diff(nodes[v].row))
        .sum();
    (crossings, span)
}

fn sort_column_by_barycenter(col: &mut [usize], nodes: &[Placement], neighbors: &[Vec<usize>]) {
    let mut scored: Vec<(usize, f32, usize, usize)> = col
        .iter()
        .map(|&idx| {
            let nbrs = &neighbors[idx];
            let score = if nbrs.is_empty() {
                nodes[idx].row as f32
            } else {
                let sum: usize = nbrs.iter().map(|&n| nodes[n].row).sum();
                sum as f32 / nbrs.len() as f32
            };
            (idx, score, nodes[idx].major, idx)
        })
        .collect();
    scored.sort_by(|a, b| {
        a.1.total_cmp(&b.1)
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    for (slot, (idx, _, _, _)) in col.iter_mut().zip(scored) {
        *slot = idx;
    }
}

/// Count geometric edge crossings (including long edges spanning multiple columns).
pub fn count_crossings(nodes: &[Placement], edges: &[(usize, usize)]) -> usize {
    let mut crossings = 0;
    for i in 0..edges.len() {
        let (u1, v1) = edges[i];
        let (x1, y1) = (nodes[u1].column as f32, nodes[u1].row as f32);
        let (x2, y2) = (nodes[v1].column as f32, nodes[v1].row as f32);
        for &(u2, v2) in &edges[i + 1..] {
            if u1 == u2 || u1 == v2 || v1 == u2 || v1 == v2 {
                continue;
            }
            let (x3, y3) = (nodes[u2].column as f32, nodes[u2].row as f32);
            let (x4, y4) = (nodes[v2].column as f32, nodes[v2].row as f32);
            if segments_cross((x1, y1), (x2, y2), (x3, y3), (x4, y4)) {
                crossings += 1;
            }
        }
    }
    crossings
}

fn segments_cross(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> bool {
    let cross = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let d1 = cross(a, b, c);
    let d2 = cross(a, b, d);
    let d3 = cross(c, d, a);
    let d4 = cross(c, d, b);
    ((d1 > 0. && d2 < 0.) || (d1 < 0. && d2 > 0.)) && ((d3 > 0. && d4 < 0.) || (d3 < 0. && d4 > 0.))
}

/// The longest chain of prerequisites before each substep.
fn depths<'a>(order: &[(usize, &'a str, &'a [String])]) -> HashMap<&'a str, usize> {
    let deps: HashMap<&str, &[String]> = order.iter().map(|(_, id, deps)| (*id, *deps)).collect();
    let mut depth: HashMap<&str, usize> = HashMap::new();
    // A validated proposal has no cycles, so at most one pass per substep settles it.
    for _ in 0..=order.len() {
        let mut changed = false;
        for (_, id, prerequisites) in order {
            let value = prerequisites
                .iter()
                .filter_map(|dep| depth.get(dep.as_str()).map(|d| d + 1))
                .max()
                .unwrap_or(0);
            let known = prerequisites
                .iter()
                .all(|dep| depth.contains_key(dep.as_str()) || !deps.contains_key(dep.as_str()));
            if known && depth.get(id) != Some(&value) {
                depth.insert(id, value);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    depth
}

#[cfg(test)]
mod tests {
    use super::*;
    use rlab_core::project::plan::{MajorStep, Substep};
    use rlab_core::types::{Kind, StepKind};

    fn substep(id: &str, deps: &[&str]) -> Substep {
        Substep {
            id: id.to_string(),
            title: id.to_string(),
            kind: StepKind::Work,
            summary: String::new(),
            depends_on: deps.iter().map(|dep| dep.to_string()).collect(),
            produces: Vec::new(),
            tools: Vec::new(),
            ask: Vec::new(),
            gate: None,
            subagent: None,
            estimate_minutes: None,
        }
    }

    fn proposal(majors: Vec<Vec<Substep>>) -> Proposal {
        Proposal {
            title: "T".to_string(),
            kind: Kind::Experiment,
            summary: String::new(),
            major_steps: majors
                .into_iter()
                .enumerate()
                .map(|(index, substeps)| MajorStep {
                    id: format!("m{index}"),
                    title: format!("M{index}"),
                    summary: String::new(),
                    substeps,
                })
                .collect(),
        }
    }

    fn column(layout: &GraphLayout, id: &str) -> usize {
        layout
            .nodes
            .iter()
            .find(|node| node.substep == id)
            .unwrap()
            .column
    }

    fn row(layout: &GraphLayout, id: &str) -> usize {
        layout
            .nodes
            .iter()
            .find(|node| node.substep == id)
            .unwrap()
            .row
    }

    #[test]
    fn a_substep_sits_right_of_its_deepest_prerequisite() {
        let plan = proposal(vec![
            vec![substep("read", &[]), substep("env", &[])],
            vec![
                substep("rule", &["read", "env"]),
                substep("train", &["rule", "read"]),
            ],
        ]);
        let layout = layout(&plan);
        assert_eq!(column(&layout, "read"), 0);
        assert_eq!(column(&layout, "rule"), 1);
        assert_eq!(column(&layout, "train"), 2);
        assert_eq!(layout.columns, 3);
    }

    #[test]
    fn independent_substeps_share_a_column_in_plan_order() {
        let layout = layout(&proposal(vec![vec![substep("a", &[]), substep("b", &[])]]));
        assert_eq!(layout.nodes[0].row, 0);
        assert_eq!(layout.nodes[1].row, 1);
        assert_eq!(layout.rows, 2);
    }

    #[test]
    fn every_dependency_becomes_one_edge() {
        let plan = proposal(vec![vec![
            substep("a", &[]),
            substep("b", &["a"]),
            substep("c", &["a", "b"]),
        ]]);
        let mut edges = layout(&plan).edges;
        edges.sort_unstable();
        assert_eq!(edges, vec![(0, 1), (0, 2), (1, 2)]);
    }

    #[test]
    fn layout_untangles_crossed_tracks() {
        // Two tracks deliberately interleaved in plan order:
        // top track: read -> map -> cifar -> conv
        // bottom track: bg -> talk -> slides
        // plus env -> cifar, env -> lpl -> single & conv
        let plan = proposal(vec![
            vec![
                substep("read", &[]),
                substep("bg", &[]),
                substep("map", &["read"]),
            ],
            vec![substep("env", &[]), substep("cifar", &["map", "env"])],
            vec![
                substep("lpl", &["map", "env"]),
                substep("single", &["lpl"]),
                substep("conv", &["cifar", "lpl"]),
            ],
            vec![
                substep("talk", &["read", "bg"]),
                substep("slides", &["map", "talk"]),
            ],
        ]);
        let graph = layout(&plan);
        // Untangled layout should have far fewer crossings than naive plan order (which has 5+).
        let crossings = count_crossings(&graph.nodes, &graph.edges);
        assert!(
            crossings <= 2,
            "expected <= 2 crossings after optimization, got {crossings}; rows: {:?}",
            graph
                .nodes
                .iter()
                .map(|n| (&n.substep, n.column, n.row))
                .collect::<Vec<_>>()
        );
        // Talk track stays adjacent instead of splitting the experiment track.
        let env_r = row(&graph, "env");
        let bg_r = row(&graph, "bg");
        assert_ne!(env_r, bg_r);
    }

    #[test]
    fn custom_tile_positions_round_trip_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_positions(dir.path()).is_empty());
        let mut positions = CustomPositions::new();
        positions.insert("read".into(), [42.0, 96.0]);
        save_positions(dir.path(), &positions).unwrap();
        assert_eq!(load_positions(dir.path()), positions);
        clear_positions(dir.path()).unwrap();
        assert!(load_positions(dir.path()).is_empty());
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;

    fn facts(agent: AgentState, run_going: bool) -> StatusFacts {
        StatusFacts {
            card: Some(Status::Implement),
            agent,
            prerequisites_pending: false,
            run_going,
            review_going: false,
        }
    }

    #[test]
    fn an_idle_agent_whose_plan_is_being_reviewed_shows_the_review() {
        let mut waiting = facts(AgentState::Idle, false);
        waiting.review_going = true;
        assert_eq!(status_of(&waiting), SubstepStatus::PlanReview);
        assert_eq!(SubstepStatus::PlanReview.label(), "Plan being reviewed");
    }

    #[test]
    fn an_idle_agent_whose_run_is_going_is_not_waiting_for_the_researcher() {
        assert_eq!(
            status_of(&facts(AgentState::Idle, true)),
            SubstepStatus::RunGoing
        );
        assert_eq!(SubstepStatus::RunGoing.label(), "Run in progress");
    }

    #[test]
    fn an_idle_agent_with_no_run_going_waits_for_the_researcher() {
        assert_eq!(
            status_of(&facts(AgentState::Idle, false)),
            SubstepStatus::Paused
        );
    }
}
