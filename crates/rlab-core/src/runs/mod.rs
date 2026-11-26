//! Runs: executing a card's `run.sh` locally, over SSH or on Slurm, and reading results.

pub mod budget;
pub mod env;
pub mod metrics;
pub mod record;
pub mod runner;
pub mod targets;

pub use record::{RunKind, RunRecord, RunState};
