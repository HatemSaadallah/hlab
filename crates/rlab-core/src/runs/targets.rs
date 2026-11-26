//! Where runs execute: this machine, a machine over SSH, or a Slurm cluster.
//!
//! Targets are shared by all projects, in `~/.config/rlab/targets.toml`:
//!
//! ```toml
//! [targets.lab]
//! kind = "ssh"
//! host = "lab-gpu"            # an alias from ~/.ssh/config
//! workdir = "/scratch/me/rlab"
//! env_setup = "source ~/.bashrc"
//!
//! [targets.cluster]
//! kind = "slurm"
//! host = "hpc-login"
//! workdir = "/work/me/rlab"
//! env_setup = "module load cuda/12.4"
//! partition = "gpu"
//! gres = "gpu:a100:1"
//! time = "04:00:00"
//! mem = "32G"
//! cpus = 8
//! ```
//!
//! `local` always exists. rlab uses the system `ssh` and `rsync`, so keys and agents
//! stay with OpenSSH and never pass through rlab.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};

pub const LOCAL: &str = "local";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    #[default]
    Local,
    Ssh,
    Slurm,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
pub struct Target {
    #[serde(default)]
    pub kind: TargetKind,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub workdir: Option<String>,
    #[serde(default)]
    pub env_setup: Option<String>,
    #[serde(default)]
    pub partition: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub gres: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub mem: Option<String>,
    #[serde(default)]
    pub cpus: Option<u32>,
}

impl Target {
    pub fn host(&self, name: &str) -> Result<&str> {
        self.host
            .as_deref()
            .ok_or_else(|| Error::Config(format!("target `{name}` needs a `host`")))
    }

    pub fn workdir(&self, name: &str) -> Result<&str> {
        self.workdir
            .as_deref()
            .ok_or_else(|| Error::Config(format!("target `{name}` needs a `workdir`")))
    }
}

#[derive(Debug, Deserialize, Default)]
struct TargetsFile {
    #[serde(default)]
    targets: BTreeMap<String, Target>,
}

pub fn targets_path() -> Option<PathBuf> {
    crate::rules::global_dir().and_then(|rules| rules.parent().map(|dir| dir.join("targets.toml")))
}

/// Every configured target, plus `local`.
pub fn load(path: Option<&Path>) -> Result<BTreeMap<String, Target>> {
    let mut targets = match path.map(|path| (path, std::fs::read_to_string(path))) {
        Some((path, Ok(text))) => {
            let file: TargetsFile =
                toml::from_str(&text).map_err(|err| Error::from(err).in_file(path))?;
            file.targets
        }
        Some((_, Err(err))) if err.kind() != std::io::ErrorKind::NotFound => {
            return Err(Error::Io {
                path: path.expect("path is set").to_path_buf(),
                source: err,
            });
        }
        _ => BTreeMap::new(),
    };
    targets.entry(LOCAL.to_string()).or_default();
    Ok(targets)
}

pub fn find(name: &str) -> Result<Target> {
    let targets = load(targets_path().as_deref())?;
    targets
        .get(name)
        .cloned()
        .ok_or_else(|| Error::Config(format!("no target named `{name}` in targets.toml")))
}

/// The `#SBATCH` header for a Slurm target.
pub fn sbatch_header(target: &Target, job_name: &str, log: &str) -> String {
    let mut lines = vec![
        "#!/bin/bash".to_string(),
        format!("#SBATCH --job-name={job_name}"),
        format!("#SBATCH --output={log}"),
        format!("#SBATCH --error={log}"),
    ];
    let options = [
        ("partition", &target.partition),
        ("account", &target.account),
        ("gres", &target.gres),
        ("time", &target.time),
        ("mem", &target.mem),
    ];
    for (flag, value) in options {
        if let Some(value) = value {
            lines.push(format!("#SBATCH --{flag}={value}"));
        }
    }
    if let Some(cpus) = target.cpus {
        lines.push(format!("#SBATCH --cpus-per-task={cpus}"));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_target_always_exists() {
        let targets = load(None).unwrap();
        assert_eq!(targets[LOCAL].kind, TargetKind::Local);
    }

    #[test]
    fn slurm_target_is_read_from_toml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.toml");
        std::fs::write(&path, "[targets.hpc]\nkind = \"slurm\"\nhost = \"login\"\nworkdir = \"/w\"\ngres = \"gpu:1\"\ntime = \"01:00:00\"\n").unwrap();
        let targets = load(Some(&path)).unwrap();
        assert_eq!(targets["hpc"].kind, TargetKind::Slurm);
        assert_eq!(targets["hpc"].host("hpc").unwrap(), "login");
    }

    #[test]
    fn sbatch_header_lists_only_the_options_set() {
        let target = Target {
            kind: TargetKind::Slurm,
            partition: Some("gpu".into()),
            gres: Some("gpu:a100:1".into()),
            cpus: Some(8),
            ..Target::default()
        };
        let header = sbatch_header(&target, "e0001-r1", "log.txt");
        assert!(header.contains("#SBATCH --partition=gpu"));
        assert!(header.contains("#SBATCH --gres=gpu:a100:1"));
        assert!(header.contains("#SBATCH --cpus-per-task=8"));
        assert!(!header.contains("--account"));
    }
}
