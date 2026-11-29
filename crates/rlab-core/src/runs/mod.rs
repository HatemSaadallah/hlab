//! Runs: executing a card's `run.sh` locally, over SSH or on Slurm, and reading results.

pub mod budget;
pub mod env;
pub mod fingerprint;
pub mod gpu;
pub mod metrics;
pub mod record;
pub mod runner;
pub mod target_edit;
pub mod targets;
pub mod vpn;
pub mod vram;

pub use record::RunRecord;
