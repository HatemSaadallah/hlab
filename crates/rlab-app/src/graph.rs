//! Laying out a workflow as a graph: one node per substep, placed in columns by
//! dependency depth so every arrow points right, and in rows grouped by major step.

use std::collections::HashMap;

use rlab_core::project::Project;
use rlab_core::project::plan::{Proposal, WorkflowManifest};
use rlab_core::types::Status;

use crate::agents::Agents;
use crate::agents::state::AgentState;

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
    /// The independent checker is reviewing it.
    Checking,
    Done,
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
            SubstepStatus::Checking => "Being checked",
            SubstepStatus::Done => "Done",
            SubstepStatus::Blocked => "Blocked",
            SubstepStatus::Abandoned => "Abandoned",
        }
    }
}

/// The status of every substep of `manifest`, by substep id.
pub fn substep_statuses(
    manifest: &WorkflowManifest,
    project: &Project,
    agents: &Agents,
) -> HashMap<String, SubstepStatus> {
    manifest
        .tasks
        .iter()
        .map(|(substep, task)| {
            let card_status = project.card(task).map(|card| card.meta.status);
            let status = match card_status {
                Some(Status::Done) => SubstepStatus::Done,
                Some(Status::Check) => SubstepStatus::Checking,
                Some(Status::Blocked) => SubstepStatus::Blocked,
                Some(Status::Abandoned) => SubstepStatus::Abandoned,
                Some(Status::NeedsYou) => SubstepStatus::NeedsYou,
                _ => match agents.state(task) {
                    AgentState::Working { .. } => SubstepStatus::Working,
                    AgentState::Queued => SubstepStatus::Queued,
                    AgentState::NeedsYou | AgentState::LimitReached => SubstepStatus::NeedsYou,
                    AgentState::Idle | AgentState::Snoozed { .. } => SubstepStatus::Paused,
                    AgentState::NotStarted | AgentState::Stopped
                        if !manifest.waiting_on(project, substep).is_empty() =>
                    {
                        SubstepStatus::Waiting
                    }
                    AgentState::NotStarted | AgentState::Stopped => SubstepStatus::Ready,
                },
            };
            (substep.clone(), status)
        })
        .collect()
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

/// Lay out a validated (acyclic) proposal.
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
    let mut rows = 0;
    for column in 0..columns {
        // Within a column keep the plan's order, so a major step's substeps stay together.
        let mut row = 0;
        for node in nodes.iter_mut().filter(|node| node.column == column) {
            node.row = row;
            row += 1;
        }
        rows = rows.max(row);
    }
    let index: HashMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(position, (_, id, _))| (*id, position))
        .collect();
    let edges = order
        .iter()
        .enumerate()
        .flat_map(|(target, (_, _, deps))| {
            let index = &index;
            deps.iter()
                .filter_map(move |dep| index.get(dep.as_str()).map(|source| (*source, target)))
        })
        .collect();
    GraphLayout {
        nodes,
        edges,
        columns,
        rows,
    }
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
}
