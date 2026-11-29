//! Core of rlab: the research project format, cards, playbooks, traces and flows.

pub mod agent;
pub mod checker;
pub mod compute;
pub mod data;
pub mod deck;
pub mod error;
pub mod git;
pub mod project;
pub mod runs;
pub mod skills;
pub mod types;
pub mod util;
pub mod workflow;

pub use error::{Error, Result};
