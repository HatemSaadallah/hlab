//! Driving Claude Code in stream-json mode for one card.

pub mod agy;
pub mod codex;
pub mod harness_guard;
pub mod harness_policy;
pub mod mcp;
pub mod prompt;
pub mod protocol;
pub mod registry;
pub mod session;
pub mod subagents;
pub mod tokens;
pub mod tools;

pub use agy::AgySession;
pub use codex::CodexSession;
pub use protocol::{AgentEvent, LimitStatus, PermissionRequest, TokenUsage, Usage};
pub use session::{AgentSession, ClaudeSession, SessionConfig};

/// The agent id of the project lead, the agent behind the project chat. Its session and
/// trace are keyed by this id, like a card's.
pub const LEAD_ID: &str = "lead";
