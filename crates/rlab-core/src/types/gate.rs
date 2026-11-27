//! The gates a card passes, and the state of each.

use serde::{Deserialize, Serialize};

/// Result of one gate, written as `pending`, `pass` or `fail@<n>` where `n` is the
/// attempt or verdict number that failed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum GateState {
    Pending,
    Pass,
    Fail(u32),
}

impl TryFrom<String> for GateState {
    type Error = String;

    fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
        match text.as_str() {
            "pending" => Ok(GateState::Pending),
            "pass" => Ok(GateState::Pass),
            other => other
                .strip_prefix("fail@")
                .and_then(|number| number.parse().ok())
                .map(GateState::Fail)
                .ok_or_else(|| {
                    format!("gate state must be pending, pass or fail@<n>, got `{other}`")
                }),
        }
    }
}

impl From<GateState> for String {
    fn from(state: GateState) -> String {
        match state {
            GateState::Pending => "pending".to_string(),
            GateState::Pass => "pass".to_string(),
            GateState::Fail(number) => format!("fail@{number}"),
        }
    }
}
