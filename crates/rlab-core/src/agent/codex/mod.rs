//! Driving Codex via `codex app-server` (JSON-RPC 2.0 on stdio).
//!
//! - [`requests`]: what Assay sends (launch arguments, client requests).
//! - [`server_requests`], [`user_input`], [`pending`]: requests Codex sends Assay, and
//!   the replies to them.
//! - [`notifications`], [`items`], [`rate_limits`]: Codex notifications as [`AgentEvent`]s.
//! - [`state`], [`handshake`], [`turns`]: the handshake and turn state machine.
//! - [`session`]: the process and its reader and writer threads.
//!
//! [`AgentEvent`]: crate::agent::protocol::AgentEvent

mod handshake;
mod items;
mod models;
mod notifications;
mod pending;
mod rate_limits;
mod requests;
mod server_requests;
mod session;
mod state;
mod turns;
mod user_input;

pub use session::CodexSession;

use serde_json::Value;

/// A JSON string field, or empty when it is missing or not a string.
fn text_field(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

#[cfg(test)]
pub(crate) fn test_config() -> crate::agent::session::SessionConfig {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use crate::types::{AgentBackend, Billing, Effort, Model, PermissionMode};

    crate::agent::session::SessionConfig {
        agent_backend: AgentBackend::Codex,
        claude: PathBuf::from("claude"),
        codex: PathBuf::from("codex"),
        agy: PathBuf::from("agy"),
        codex_model: None,
        agy_model: None,
        codex_thread_id: None,
        agy_session_id: None,
        rlab: PathBuf::from("/usr/local/bin/rlab"),
        project: PathBuf::from("/proj/my study"),
        card_id: "e0001".into(),
        session_id: "s1".into(),
        resume: false,
        model: Model::Default,
        effort: Effort::Default,
        permission_mode: PermissionMode::AcceptEdits,
        backend: Billing::Subscription,
        mcp_servers: BTreeMap::new(),
        system_prompt: "contract".into(),
        skills: Default::default(),
    }
}

#[cfg(test)]
mod tests;
