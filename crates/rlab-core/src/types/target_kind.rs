//! Where a run executes.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    #[default]
    Local,
    Ssh,
    Slurm,
}

impl TargetKind {
    /// As written in `targets.toml`.
    pub fn name(self) -> &'static str {
        match self {
            TargetKind::Local => "local",
            TargetKind::Ssh => "ssh",
            TargetKind::Slurm => "slurm",
        }
    }

    /// For the researcher.
    pub fn label(self) -> &'static str {
        match self {
            TargetKind::Local => "This computer",
            TargetKind::Ssh => "SSH server",
            TargetKind::Slurm => "Slurm cluster",
        }
    }
}
