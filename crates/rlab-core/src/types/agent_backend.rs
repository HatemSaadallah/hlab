//! Which coding agent does the work: Claude Code, Codex, or Antigravity (AGY).

use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum AgentBackend {
    #[default]
    Claude,
    Codex,
    Agy,
}

impl AgentBackend {
    pub const ALL: [AgentBackend; 3] =
        [AgentBackend::Claude, AgentBackend::Codex, AgentBackend::Agy];

    pub fn as_str(self) -> &'static str {
        match self {
            AgentBackend::Claude => "claude",
            AgentBackend::Codex => "codex",
            AgentBackend::Agy => "agy",
        }
    }

    /// The short product name, as the researcher knows it.
    pub fn label(self) -> &'static str {
        match self {
            AgentBackend::Claude => "Claude",
            AgentBackend::Codex => "Codex",
            AgentBackend::Agy => "AGY",
        }
    }

    /// Primary fallback backend when this one cannot continue.
    pub fn other(self) -> AgentBackend {
        match self {
            AgentBackend::Claude => AgentBackend::Codex,
            AgentBackend::Codex => AgentBackend::Claude,
            AgentBackend::Agy => AgentBackend::Claude,
        }
    }

    /// The other two backends that can take over when this one hits a limit.
    pub fn others(self) -> [AgentBackend; 2] {
        match self {
            AgentBackend::Claude => [AgentBackend::Codex, AgentBackend::Agy],
            AgentBackend::Codex => [AgentBackend::Claude, AgentBackend::Agy],
            AgentBackend::Agy => [AgentBackend::Claude, AgentBackend::Codex],
        }
    }
}
