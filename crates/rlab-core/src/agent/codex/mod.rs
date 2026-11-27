//! Driving Codex via `codex app-server` (JSON-RPC 2.0 on stdio).

pub mod protocol;
pub mod session;

pub use session::CodexSession;
