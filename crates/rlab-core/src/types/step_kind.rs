//! How a playbook step is carried out.

use serde::{Deserialize, Serialize};

/// How a step is carried out. Drives the node shape on the flow canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepKind {
    /// The agent writes code, configs or notes.
    Work,
    /// The user has to decide something before the card can go on.
    Ask,
    /// A training or evaluation run, started detached through `rlab run`.
    Run,
    /// A mechanical gate checked by Assay itself.
    Gate,
    /// The independent checker agent reviews the card.
    Check,
}

impl StepKind {
    /// Kinds a planner may give a substep; the check is always added by rlab.
    pub const PLANNABLE: [StepKind; 4] =
        [StepKind::Work, StepKind::Ask, StepKind::Run, StepKind::Gate];

    pub fn name(self) -> &'static str {
        match self {
            StepKind::Work => "work",
            StepKind::Ask => "ask",
            StepKind::Run => "run",
            StepKind::Gate => "gate",
            StepKind::Check => "check",
        }
    }
}
