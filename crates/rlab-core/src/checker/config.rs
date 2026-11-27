//! Checker settings, from `research/rlab.toml`:
//!
//! ```toml
//! [check]
//! checkers = ["codex"]      # which checkers review a card
//! policy = "all"            # all | any | majority must pass
//!
//! [checkers.codex]
//! backend = "codex"         # codex | claude | command
//! model = "gpt-5.5"         # optional
//! rubric = "research/checkers/strict.md"   # optional extra instructions
//!
//! [checkers.mine]
//! backend = "command"
//! command = ["python", "tools/my_checker.py"]   # prints verdict JSON on stdout
//! ```
//!
//! Without a file, one Codex checker reviews every card.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    #[default]
    Codex,
    Claude,
    Command,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CheckerConfig {
    #[serde(default)]
    pub backend: Backend,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub rubric: Option<PathBuf>,
    /// Program and arguments for the `command` backend.
    #[serde(default)]
    pub command: Vec<String>,
    #[serde(default = "default_timeout")]
    pub timeout_min: u64,
}

fn default_timeout() -> u64 {
    15
}

impl Default for CheckerConfig {
    fn default() -> Self {
        CheckerConfig {
            backend: Backend::default(),
            model: None,
            rubric: None,
            command: Vec::new(),
            timeout_min: default_timeout(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Policy {
    #[default]
    All,
    Any,
    Majority,
}

impl Policy {
    pub fn passes(self, passed: usize, total: usize) -> bool {
        match self {
            Policy::All => passed == total && total > 0,
            Policy::Any => passed > 0,
            Policy::Majority => passed * 2 > total,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
pub struct CheckSettings {
    #[serde(default)]
    pub checkers: Vec<String>,
    #[serde(default)]
    pub policy: Policy,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
pub struct ProjectChecks {
    #[serde(default)]
    pub check: CheckSettings,
    #[serde(default)]
    pub checkers: BTreeMap<String, CheckerConfig>,
}

impl ProjectChecks {
    pub fn load(root: &Path) -> Result<ProjectChecks> {
        let path = root.join("research").join("rlab.toml");
        let mut checks = match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|err| Error::from(err).in_file(&path))?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => ProjectChecks::default(),
            Err(source) => return Err(Error::Io { path, source }),
        };
        if checks.checkers.is_empty() {
            checks
                .checkers
                .insert("codex".to_string(), CheckerConfig::default());
        }
        if checks.check.checkers.is_empty() {
            checks.check.checkers = checks.checkers.keys().cloned().collect();
        }
        Ok(checks)
    }

    /// The checkers to run, in order, with their settings.
    pub fn selected(&self) -> Result<Vec<(String, CheckerConfig)>> {
        self.check
            .checkers
            .iter()
            .map(|name| {
                self.checkers
                    .get(name)
                    .map(|config| (name.clone(), config.clone()))
                    .ok_or_else(|| {
                        Error::Config(format!(
                            "[check] names checker `{name}` but there is no [checkers.{name}]"
                        ))
                    })
            })
            .collect()
    }
}

pub fn with_primary_checker(
    text: &str,
    name: &str,
    backend: Backend,
    model: Option<&str>,
) -> std::result::Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Checker name cannot be empty.".into());
    }
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|err: toml_edit::TomlError| format!("Invalid TOML: {err}"))?;
    if document.get("checkers").is_none() {
        document["checkers"] = toml_edit::table();
    }
    let checkers = document["checkers"]
        .as_table_mut()
        .ok_or_else(|| "[checkers] must be a TOML table.".to_string())?;
    if !checkers.contains_key(name) {
        checkers.insert(name, toml_edit::table().into());
    }
    let checker = checkers
        .get_mut(name)
        .and_then(toml_edit::Item::as_table_mut)
        .ok_or_else(|| format!("[checkers.{name}] must be a TOML table."))?;
    checker["backend"] = toml_edit::value(match backend {
        Backend::Codex => "codex",
        Backend::Claude => "claude",
        Backend::Command => "command",
    });
    match model.map(str::trim).filter(|model| !model.is_empty()) {
        Some(model) => checker["model"] = toml_edit::value(model),
        None => {
            checker.remove("model");
        }
    }
    Ok(document.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_config_means_one_codex_checker() {
        let dir = tempfile::tempdir().unwrap();
        let checks = ProjectChecks::load(dir.path()).unwrap();
        let selected = checks.selected().unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].1.backend, Backend::Codex);
        assert_eq!(selected[0].1.timeout_min, 15);
    }

    #[test]
    fn policies_count_passing_checkers() {
        assert!(Policy::All.passes(2, 2));
        assert!(!Policy::All.passes(1, 2));
        assert!(Policy::Any.passes(1, 3));
        assert!(Policy::Majority.passes(2, 3));
        assert!(!Policy::Majority.passes(1, 2));
    }

    #[test]
    fn configured_checkers_are_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("research")).unwrap();
        let toml = "[check]\ncheckers = [\"mine\"]\npolicy = \"any\"\n\n[checkers.mine]\nbackend = \"command\"\ncommand = [\"./check.sh\"]\n";
        std::fs::write(dir.path().join("research/rlab.toml"), toml).unwrap();
        let checks = ProjectChecks::load(dir.path()).unwrap();
        let selected = checks.selected().unwrap();
        assert_eq!(selected[0].0, "mine");
        assert_eq!(selected[0].1.command, vec!["./check.sh"]);
        assert_eq!(checks.check.policy, Policy::Any);
    }

    #[test]
    fn primary_checker_update_preserves_policy_and_other_checker_settings() {
        let original = "# keep this note\n[check]\ncheckers = [\"codex\"]\npolicy = \"any\"\n\n[checkers.codex]\nrubric = \"research/rubric.md\"\ntimeout_min = 20\n";
        let updated =
            with_primary_checker(original, "codex", Backend::Claude, Some("fable")).unwrap();
        assert!(updated.contains("# keep this note"));
        assert!(updated.contains("policy = \"any\""));
        assert!(updated.contains("rubric = \"research/rubric.md\""));
        assert!(updated.contains("timeout_min = 20"));
        let checks: ProjectChecks = toml::from_str(&updated).unwrap();
        let selected = checks.selected().unwrap();
        assert_eq!(selected[0].1.backend, Backend::Claude);
        assert_eq!(selected[0].1.model.as_deref(), Some("fable"));
    }
}
