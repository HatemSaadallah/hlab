//! What a run is for.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunKind {
    /// A few steps to prove the pipeline works.
    Smoke,
    /// The pre-registered run.
    Full,
}
