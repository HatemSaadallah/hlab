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
//! `local` always exists. Assay uses the system `ssh` and `rsync`, so keys and agents
//! stay with OpenSSH and never pass through rlab.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::types::TargetKind;

pub const LOCAL: &str = "local";
/// Hugging Face Jobs: built in, so it needs no entry in a targets file.
pub const HF: &str = "hf";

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
    /// Slurm QoS, when the partition needs one (`--qos`).
    #[serde(default)]
    pub qos: Option<String>,
    /// The VPN this connection needs (`[targets.<name>.vpn]`). Each connection has its own,
    /// so different connections can sit behind different VPNs.
    #[serde(default)]
    pub vpn: Option<super::vpn::Vpn>,
    #[serde(default)]
    pub gres: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub mem: Option<String>,
    #[serde(default)]
    pub cpus: Option<u32>,
    /// Hugging Face hardware for this run (`--flavor`); the spending rules' default if unset.
    #[serde(default)]
    pub flavor: Option<String>,
    /// The container image a Hugging Face job runs in.
    #[serde(default)]
    pub image: Option<String>,
    /// The most hours a Hugging Face run may take (`--max-hours`).
    #[serde(default)]
    pub max_hours: Option<f64>,
    /// The researcher approved this run's cost (`--approved`); never read from a file.
    #[serde(skip)]
    pub approved: bool,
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
pub struct TargetsFile {
    #[serde(default)]
    pub targets: BTreeMap<String, Target>,
}

/// Read a targets file; a missing file is empty.
pub fn read_file(path: &Path) -> Result<TargetsFile> {
    let Some(text) = crate::util::fs::read_optional(path)? else {
        return Ok(TargetsFile::default());
    };
    parse_file(&text).map_err(|err| err.in_file(path))
}

/// Parse the text of a targets file, with the checks reading one applies.
pub fn parse_file(text: &str) -> Result<TargetsFile> {
    let file: TargetsFile = toml::from_str(text).map_err(Error::from)?;
    for (name, target) in &file.targets {
        check(name, target)?;
    }
    Ok(file)
}

/// The checks every target passes before Assay uses it: each setting on one line, and an
/// ssh login ssh cannot mistake for one of its own options.
pub fn check(name: &str, target: &Target) -> Result<()> {
    check_one_line(name, target)?;
    check_host(name, target.host.as_deref())
}

/// A targets file may come with a cloned project, and the host goes on ssh's and rsync's
/// command lines: `-oProxyCommand=…` there would run a command on this computer.
fn check_host(name: &str, host: Option<&str>) -> Result<()> {
    let Some(host) = host else {
        return Ok(());
    };
    if host.starts_with('-') || host.contains(char::is_whitespace) {
        return Err(Error::Config(format!(
            "target `{name}`: `host` must be an ssh login such as `you@cluster.university.edu`, without spaces or a leading `-`"
        )));
    }
    Ok(())
}

/// Every setting becomes part of an ssh command or an `#SBATCH` line, so a line break would
/// smuggle in other options. Each Slurm option has its own field (e.g. `qos`).
fn check_one_line(name: &str, target: &Target) -> Result<()> {
    let fields = [
        ("label", &target.label),
        ("host", &target.host),
        ("workdir", &target.workdir),
        ("env_setup", &target.env_setup),
        ("partition", &target.partition),
        ("account", &target.account),
        ("qos", &target.qos),
        ("gres", &target.gres),
        ("time", &target.time),
        ("mem", &target.mem),
    ];
    let vpn = target.vpn.clone().unwrap_or_default();
    let vpn_fields = [
        ("vpn.portal", &vpn.portal),
        ("vpn.connection", &vpn.connection),
        ("vpn.interface", &vpn.interface),
    ];
    for (field, value) in fields.into_iter().chain(vpn_fields) {
        if value
            .as_deref()
            .is_some_and(|value| value.contains(['\n', '\r']))
        {
            return Err(Error::Config(format!(
                "target `{name}`: `{field}` must be one line; give each Slurm option its own field (e.g. `qos = \"stud\"`)"
            )));
        }
    }
    Ok(())
}

pub fn targets_path() -> Option<PathBuf> {
    crate::project::rules::global_dir()
        .and_then(|rules| rules.parent().map(|dir| dir.join("targets.toml")))
}

/// Every configured target, plus `local`.
pub fn load(path: Option<&Path>) -> Result<BTreeMap<String, Target>> {
    let mut targets = match path {
        Some(path) => read_file(path)?.targets,
        None => BTreeMap::new(),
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
    let targets = load_for(root)?;
    if name == HF && !targets.contains_key(HF) {
        return Ok(Target {
            label: Some("Hugging Face".to_string()),
            kind: TargetKind::Hf,
            ..Target::default()
        });
    }
    targets.get(name).cloned().ok_or_else(|| {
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
        ("qos", &target.qos),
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
    fn target_text_is_checked_like_a_file() {
        let file = parse_file("[targets.hpc]\nkind = \"slurm\"\nhost = \"login\"\n").unwrap();
        assert_eq!(file.targets["hpc"].kind, TargetKind::Slurm);
        assert!(parse_file("[targets.hpc]\nkind = \"slurm\"\nhost = \"a\\nb\"\n").is_err());
        assert!(parse_file("[targets.hpc\n").is_err());
    }

    #[test]
    fn a_host_that_reads_as_an_ssh_option_is_refused() {
        let option = "[targets.hpc]\nkind = \"ssh\"\nhost = \"-oProxyCommand=touch /tmp/x\"\n";
        assert!(
            parse_file(option)
                .unwrap_err()
                .to_string()
                .contains("leading `-`")
        );
        let spaced = "[targets.hpc]\nkind = \"ssh\"\nhost = \"me@box -oProxyCommand=x\"\n";
        assert!(parse_file(spaced).is_err());
        assert!(parse_file("[targets.hpc]\nkind = \"ssh\"\nhost = \"me@box-2.lab\"\n").is_ok());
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
