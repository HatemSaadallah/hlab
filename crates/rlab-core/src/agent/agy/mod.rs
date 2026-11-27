//! Driving Antigravity CLI (`agy acp`) via the Agent Client Protocol (ACP) over stdio.

pub mod protocol;
pub mod session;

pub use session::AgySession;
