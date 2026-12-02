//! The flow of one card: its playbook steps, each with a state derived from the card
//! and its trace. This is what the studio draws on the flow canvas.

use crate::project::card::Card;
use crate::project::playbook::Playbook;
use crate::project::trace::{TraceEvent, TraceKind};
use crate::types::{Status, StepKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Pending,
    Active,
    Done,
    Failed,
    NeedsYou,
    Stale,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowNode {
    pub step_id: String,
    pub title: String,
    pub kind: StepKind,
    pub state: NodeState,
    /// Indices into the trace of the events that belong to this step.
    pub events: Vec<usize>,
}

pub fn build(playbook: &Playbook, card: &Card, trace: &[TraceEvent]) -> Vec<FlowNode> {
    let current = playbook.step_index(&card.meta.step).unwrap_or(0);
    playbook
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let events: Vec<usize> = trace
                .iter()
                .enumerate()
                .filter(|(_, event)| event.step == step.id)
                .map(|(event_index, _)| event_index)
                .collect();
            let position = index.cmp(&current);
            let last_failed = last_check_failed(trace, &events);
            FlowNode {
                step_id: step.id.clone(),
                title: step.title.clone(),
                kind: step.kind,
                state: node_state(card.meta.status, position, step.kind, last_failed),
                events,
            }
        })
        .collect()
}

fn node_state(
    status: Status,
    position: std::cmp::Ordering,
    kind: StepKind,
    last_failed: bool,
) -> NodeState {
    use std::cmp::Ordering;
    match (status, position) {
        (Status::Done, _) => NodeState::Done,
        (_, Ordering::Less) => NodeState::Done,
        (_, Ordering::Greater) => NodeState::Pending,
        (Status::Stale, Ordering::Equal) => NodeState::Stale,
        (Status::NeedsYou | Status::Blocked, Ordering::Equal) => NodeState::NeedsYou,
        (_, Ordering::Equal) if last_failed => NodeState::Failed,
        (_, Ordering::Equal) if kind == StepKind::Ask => NodeState::NeedsYou,
        (_, Ordering::Equal) => NodeState::Active,
    }
}

/// Whether a gate or verdict failed during the current visit to a step.
/// Stops at `StepEntered` so a previous failed check does not paint a fresh retry as failed.
fn last_check_failed(trace: &[TraceEvent], events: &[usize]) -> bool {
    events
        .iter()
        .rev()
        .find_map(|&index| match trace[index].kind {
            TraceKind::Gate { passed, .. } | TraceKind::Verdict { passed, .. } => Some(!passed),
            TraceKind::StepEntered => Some(false),
            _ => None,
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::card::CardMeta;
    use crate::types::Kind;

    fn card(step: &str, status: Status) -> Card {
        Card {
            meta: CardMeta {
                id: "e0001".into(),
                kind: Kind::Experiment,
                title: "t".into(),
                playbook: "experiment".into(),
                step: step.into(),
                status,
                gates: Default::default(),
                baseline: None,
                parent: None,
                links: vec![],
                bound_hash: None,
                questions: vec![],
                budget_hours: None,
            },
            body: String::new(),
        }
    }

    fn states(nodes: &[FlowNode]) -> Vec<NodeState> {
        nodes.iter().map(|node| node.state).collect()
    }

    #[test]
    fn steps_before_current_are_done_and_after_are_pending() {
        let playbook = Playbook::bundled("experiment").unwrap();
        let nodes = build(&playbook, &card("config", Status::Implement), &[]);
        let config = playbook.step_index("config").unwrap();
        assert!(
            states(&nodes)[..config]
                .iter()
                .all(|s| *s == NodeState::Done)
        );
        assert_eq!(nodes[config].state, NodeState::Active);
        assert!(
            states(&nodes)[config + 1..]
                .iter()
                .all(|s| *s == NodeState::Pending)
        );
    }

    #[test]
    fn failed_gate_marks_current_step_failed() {
        let playbook = Playbook::bundled("experiment").unwrap();
        let gate = TraceKind::Gate {
            gate: "G1".into(),
            passed: false,
            reasons: vec![],
        };
        let trace = vec![TraceEvent::now("e0001", "prereg", gate)];
        let nodes = build(&playbook, &card("prereg", Status::Implement), &trace);
        let prereg = playbook.step_index("prereg").unwrap();
        assert_eq!(nodes[prereg].state, NodeState::Failed);
        assert_eq!(nodes[prereg].events, vec![0]);
    }

    #[test]
    fn reentering_a_step_clears_a_previous_failed_verdict() {
        let playbook = Playbook::bundled("experiment").unwrap();
        let step_id = playbook.steps.last().unwrap().id.clone();
        let trace = vec![
            TraceEvent::now("e0001", &step_id, TraceKind::StepEntered),
            TraceEvent::now(
                "e0001",
                &step_id,
                TraceKind::Verdict {
                    number: 1,
                    passed: false,
                    summary: "1 major finding".into(),
                },
            ),
            TraceEvent::now("e0001", &step_id, TraceKind::StepEntered),
        ];
        let nodes = build(&playbook, &card(&step_id, Status::Check), &trace);
        let idx = playbook.step_index(&step_id).unwrap();
        assert_eq!(nodes[idx].state, NodeState::Active);
    }

    #[test]
    fn ask_step_needs_the_user() {
        let playbook = Playbook::bundled("experiment").unwrap();
        let nodes = build(&playbook, &card("decide", Status::Plan), &[]);
        let decide = playbook.step_index("decide").unwrap();
        assert_eq!(nodes[decide].state, NodeState::NeedsYou);
    }

    #[test]
    fn done_card_has_every_step_done() {
        let playbook = Playbook::bundled("experiment").unwrap();
        let nodes = build(&playbook, &card("review", Status::Done), &[]);
        assert!(states(&nodes).iter().all(|s| *s == NodeState::Done));
    }
}
