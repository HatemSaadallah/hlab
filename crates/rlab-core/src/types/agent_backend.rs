//! Which coding agent does the work: Claude Code or Codex.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentBackend {
    #[default]
    Claude,
    Codex,
}

impl AgentBackend {
    pub const ALL: [AgentBackend; 2] = [AgentBackend::Claude, AgentBackend::Codex];

    pub fn as_str(self) -> &'static str {
        match self {
            AgentBackend::Claude => "claude",
            AgentBackend::Codex => "codex",
        }
    }

    /// The product name, as the researcher knows it.
    pub fn label(self) -> &'static str {
        match self {
            AgentBackend::Claude => "Claude",
            AgentBackend::Codex => "Codex",
        }
    }

    /// The backend to hand work to when this one cannot continue.
    pub fn other(self) -> AgentBackend {
        match self {
            AgentBackend::Claude => AgentBackend::Codex,
            AgentBackend::Codex => AgentBackend::Claude,
        }
    }
}
