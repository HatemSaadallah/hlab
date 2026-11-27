//! How much reasoning effort an agent session spends.

use serde::{Deserialize, Serialize};

/// A Claude Code `--effort` level; `Default` lets Claude Code choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    #[default]
    Default,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub const ALL: [Effort; 6] = [
        Effort::Default,
        Effort::Low,
        Effort::Medium,
        Effort::High,
        Effort::Xhigh,
        Effort::Max,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Default => "default",
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Xhigh => "xhigh",
            Effort::Max => "max",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Effort::Default => "Default",
            Effort::Low => "Low",
            Effort::Medium => "Medium",
            Effort::High => "High",
            Effort::Xhigh => "Extra high",
            Effort::Max => "Max",
        }
    }

    /// The value for `claude --effort`, or `None` to let Claude Code choose.
    pub fn flag(self) -> Option<&'static str> {
        (self != Effort::Default).then(|| self.as_str())
    }
}
