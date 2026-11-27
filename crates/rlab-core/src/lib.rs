//! Core of rlab: the research project format, cards, playbooks, traces and flows.

pub mod agent;
pub mod card;
pub mod checker;
pub mod claims;
pub mod code_gate;
pub mod data_tools;
pub mod deck;
pub mod error;
pub mod flow;
pub mod git;
pub mod gpu;
pub mod playbook;
pub mod project;
pub mod rules;
pub mod runs;
pub mod scaffold;
pub mod settings;
pub mod sources;
pub mod table;
pub mod trace;
pub mod vram;
pub mod workflow;

pub use error::{Error, Result};
