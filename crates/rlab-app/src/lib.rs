//! The studio's state and behaviour, independent of any UI toolkit: the open
//! project and selection, agent sessions, the checker, and the run monitor.
//!
//! A frontend owns a [`workspace::Workspace`], calls [`workspace::Workspace::tick`]
//! every frame, and draws what it holds. Background threads call the [`Waker`] the
//! frontend supplied to ask for a redraw.

pub mod accounts;
pub mod agents;
pub mod appearance;
pub mod autocommit;
mod check_actions;
pub mod checks;
pub mod decision_log;
pub mod eta;
pub mod git_slot;
pub mod graph;
pub mod interrupted;
pub mod monitor;
pub mod projects;
pub mod review;
pub mod second_opinions;
pub mod time;
pub mod workspace;

use std::sync::Arc;

/// Asks the frontend to redraw; called from background threads.
pub type Waker = Arc<dyn Fn() + Send + Sync>;
