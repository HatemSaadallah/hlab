//! Where a card is in its life: the board column, or a side state.

use serde::{Deserialize, Serialize};

/// Board column. Only the checker moves a card from `Check` to `Done`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Plan,
    Implement,
    Check,
    Done,
    Stale,
    Blocked,
    NeedsYou,
    Abandoned,
}

impl Status {
    /// Columns shown on the board, in order.
    pub const COLUMNS: [Status; 5] = [
        Status::Plan,
        Status::Implement,
        Status::Check,
        Status::Done,
        Status::Stale,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Status::Plan => "plan",
            Status::Implement => "implement",
            Status::Check => "check",
            Status::Done => "done",
            Status::Stale => "stale",
            Status::Blocked => "blocked",
            Status::NeedsYou => "needs-you",
            Status::Abandoned => "abandoned",
        }
    }
}
