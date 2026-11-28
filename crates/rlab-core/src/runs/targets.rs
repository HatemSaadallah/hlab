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
//! label = "Hatem"             # optional: how the studio names it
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
use crate::types::TargetKind;

pub const LOCAL: &str = "local";

#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
pub struct Target {
    /// A short name for the researcher, e.g. whose account this is ("Hatem").
    #[serde(default)]
    pub label: Option<String>,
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
    crate::project::rules::global_dir()
        .and_then(|rules| rules.parent().map(|dir| dir.join("targets.toml")))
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

/// The project's shared targets, committed with it.
pub fn project_targets_path(root: &Path) -> PathBuf {
    root.join("research/targets.toml")
}

/// Your personal targets, overlaid with the project's (the project wins on a name clash).
pub fn load_for(root: &Path) -> Result<BTreeMap<String, Target>> {
    let mut targets = load(targets_path().as_deref())?;
    let project = project_targets_path(root);
    if project.exists() {
        targets.extend(load(Some(&project))?);
    }
    Ok(targets)
}

pub fn find(root: &Path, name: &str) -> Result<Target> {
    load_for(root)?.get(name).cloned().ok_or_else(|| {
        Error::Config(format!(
            "no target named `{name}` in research/targets.toml or ~/.config/rlab/targets.toml"
        ))
    })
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
    fn project_targets_override_personal_ones() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("research")).unwrap();
        std::fs::write(
            project_targets_path(dir.path()),
            "[targets.hpc]\nkind = \"slurm\"\nhost = \"shared-login\"\nworkdir = \"/w\"\n",
        )
        .unwrap();
        let target = find(dir.path(), "hpc").unwrap();
        assert_eq!(target.host.as_deref(), Some("shared-login"));
        assert!(find(dir.path(), "local").is_ok());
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
