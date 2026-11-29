//! The gates a card passes, and the state of each.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A gate a card must pass. The id (`G0`…`G5`) is what playbooks and cards store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Gate {
    /// The playbook's entry files exist and are filled in.
    G0,
    /// Pre-registration: the plan is frozen into `run.lock`.
    G1,
    /// The run succeeded and logged the metrics the claims use.
    G2,
    /// Lint: frozen files unchanged, claims recompute, code gate, deck renders.
    G3,
    /// The independent checker's review.
    G4,
    /// Reproduction: a re-run matches within tolerance.
    G5,
}

impl Gate {
    pub const ALL: [Gate; 6] = [Gate::G0, Gate::G1, Gate::G2, Gate::G3, Gate::G4, Gate::G5];
    /// Gates a planned substep may close with. G1 needs earlier planned steps in the same
    /// playbook, and G4 belongs to the checker step Assay adds to every substep.
    pub const PLANNABLE: [Gate; 2] = [Gate::G2, Gate::G3];

    pub fn id(self) -> &'static str {
        match self {
            Gate::G0 => "G0",
            Gate::G1 => "G1",
            Gate::G2 => "G2",
            Gate::G3 => "G3",
            Gate::G4 => "G4",
            Gate::G5 => "G5",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Gate::G0 => "Spec",
            Gate::G1 => "Pre-registration",
            Gate::G2 => "Run produced",
            Gate::G3 => "Lint",
            Gate::G4 => "Review",
            Gate::G5 => "Reproduction",
        }
    }
}

impl fmt::Display for Gate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Result of one gate, written as `pending`, `pass` or `fail@<n>` where `n` is the
/// attempt or verdict number that failed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum GateState {
    Pending,
    Pass,
    Fail(u32),
    /// The researcher skipped it (e.g. the checker had run out of usage). Never a pass.
    Skipped,
}

impl TryFrom<String> for GateState {
    type Error = String;

    fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
        match text.as_str() {
            "pending" => Ok(GateState::Pending),
            "skipped" => Ok(GateState::Skipped),
            "pass" => Ok(GateState::Pass),
            other => other
                .strip_prefix("fail@")
                .and_then(|number| number.parse().ok())
                .map(GateState::Fail)
                .ok_or_else(|| {
                    format!("gate state must be pending, pass, skipped or fail@<n>, got `{other}`")
                }),
        }
    }
}

impl From<GateState> for String {
    fn from(state: GateState) -> String {
        match state {
            GateState::Pending => "pending".to_string(),
            GateState::Skipped => "skipped".to_string(),
            GateState::Pass => "pass".to_string(),
            GateState::Fail(number) => format!("fail@{number}"),
        }
    }
}
