//! Driving Antigravity CLI (`agy acp`) via the Agent Client Protocol (ACP) over stdio.

pub mod bridge;
mod form;
mod incoming;
pub mod protocol;
mod quota;
mod responses;
pub mod session;
mod state;
pub mod tools;

#[cfg(all(test, unix))]
mod tests;

pub use session::AgySession;
