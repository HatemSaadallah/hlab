//! How an agent session is billed.

/// How the session is billed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Billing {
    /// The user's Claude subscription. `ANTHROPIC_API_KEY` is removed so nothing is
    /// billed to the API by accident.
    Subscription,
    /// An API key printed by a command (Claude Code's `apiKeyHelper`), so the key itself
    /// never passes through Assay or lands in the project.
    Api { key_command: String },
}
