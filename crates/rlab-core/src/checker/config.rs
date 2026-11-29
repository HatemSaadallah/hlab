//! Checker settings, from `.rlab/rlab.toml`:
//!
//! ```toml
//! [check]
//! checkers = ["codex"]      # which checkers review a card
//! policy = "all"            # all | any | majority must pass
//! plan_review = true        # a full run needs its plan reviewed first
//!
//! [checkers.codex]
//! backend = "codex"         # codex | claude | command
//! model = "gpt-5.5"         # optional
//! rubric = ".rlab/checkers/strict.md"   # optional extra instructions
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
use crate::types::{CheckPolicy, CheckerBackend};

/// The checker a project gets when `rlab.toml` names none.
pub const DEFAULT_CHECKER: &str = "codex";

/// Every checker backend, in the order pickers offer them.
pub const CHECKER_BACKENDS: [CheckerBackend; 4] = [
    CheckerBackend::Codex,
    CheckerBackend::Claude,
    CheckerBackend::Agy,
    CheckerBackend::Command,
];

/// The value `backend = "..."` takes in `[checkers.<name>]`.
pub fn backend_key(backend: CheckerBackend) -> &'static str {
    match backend {
        CheckerBackend::Codex => "codex",
        CheckerBackend::Claude => "claude",
        CheckerBackend::Agy => "agy",
        CheckerBackend::Command => "command",
    }
}

/// The short name the researcher knows a checker backend by.
pub fn backend_label(backend: CheckerBackend) -> &'static str {
    match backend {
        CheckerBackend::Codex => "Codex",
        CheckerBackend::Claude => "Claude",
        CheckerBackend::Agy => "AGY",
        CheckerBackend::Command => "Command",
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CheckerConfig {
    #[serde(default)]
    pub backend: CheckerBackend,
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
            backend: CheckerBackend::default(),
            model: None,
            rubric: None,
            command: Vec::new(),
            timeout_min: default_timeout(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CheckSettings {
    /// Whether substeps are checked independently before they count as done. When off,
    /// every check is skipped (and recorded as skipped).
    #[serde(default = "checks_on")]
    pub enabled: bool,
    #[serde(default)]
    pub checkers: Vec<String>,
    #[serde(default)]
    pub policy: CheckPolicy,
    /// Whether a full run needs a review of its plan first (see
    /// [`super::plan_review`]).
    #[serde(default)]
    pub plan_review: bool,
}

fn checks_on() -> bool {
    true
}

impl Default for CheckSettings {
    fn default() -> Self {
        CheckSettings {
            enabled: true,
            checkers: Vec::new(),
            policy: CheckPolicy::default(),
            plan_review: false,
        }
    }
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
        let path = crate::project::layout::config_path(root);
        let mut checks = crate::util::fs::read_toml(&path)?.unwrap_or_else(ProjectChecks::default);
        if checks.checkers.is_empty() {
            checks
                .checkers
                .insert(DEFAULT_CHECKER.to_string(), CheckerConfig::default());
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
    backend: CheckerBackend,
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
        checkers.insert(name, toml_edit::table());
    }
    let checker = checkers
        .get_mut(name)
        .and_then(toml_edit::Item::as_table_mut)
        .ok_or_else(|| format!("[checkers.{name}] must be a TOML table."))?;
    checker["backend"] = toml_edit::value(backend_key(backend));
    match model.map(str::trim).filter(|model| !model.is_empty()) {
        Some(model) => checker["model"] = toml_edit::value(model),
        None => {
            checker.remove("model");
        }
    }
    Ok(document.to_string())
}

/// Point the project's first checker at `backend` and `model` in `.rlab/rlab.toml`. A
/// file Assay cannot read or parse is an error and is left as it is.
pub fn save_primary_checker(
    root: &Path,
    name: &str,
    backend: CheckerBackend,
    model: Option<&str>,
) -> Result<()> {
    let path = crate::project::layout::config_path(root);
    let existing = crate::util::fs::read_optional(&path)?.unwrap_or_default();
    let updated = with_primary_checker(&existing, name, backend, model)
        .map_err(|err| Error::Config(format!("{}: {err}", path.display())))?;
    crate::util::fs::write_atomic(&path, updated)
}

/// Where the model a checker runs comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelSource {
    /// The project names it in `[checkers.<name>] model`.
    Project,
    /// The backend's own configuration file, which Assay only reads: whether the
    /// researcher's sign-in accepts that model is not known until a check runs.
    BackendDefault(PathBuf),
    /// Nothing says; the backend picks.
    Unknown,
}

/// The model a checker runs and its reasoning effort, as far as Assay can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveModel {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub source: ModelSource,
}

impl EffectiveModel {
    fn unknown() -> EffectiveModel {
        EffectiveModel {
            model: None,
            effort: None,
            source: ModelSource::Unknown,
        }
    }
}

/// The project's setting, else the backend's own default (Codex keeps it in
/// `$CODEX_HOME/config.toml`, default `~/.codex/config.toml`; AGY in
/// `~/.gemini/antigravity-cli/settings.json`). This reads files, so callers cache it.
pub fn effective_model(checker: &CheckerConfig) -> EffectiveModel {
    if checker.model.is_some() {
        return EffectiveModel {
            model: checker.model.clone(),
            effort: None,
            source: ModelSource::Project,
        };
    }
    match checker.backend {
        CheckerBackend::Codex => codex_default_model(),
        CheckerBackend::Agy => match (effective_agy_model(), agy_settings_path()) {
            (Some(model), Some(path)) => EffectiveModel {
                model: Some(model),
                effort: None,
                source: ModelSource::BackendDefault(path),
            },
            _ => EffectiveModel::unknown(),
        },
        CheckerBackend::Claude | CheckerBackend::Command => EffectiveModel::unknown(),
    }
}

/// The model and reasoning effort in Codex's own `config.toml`.
fn codex_default_model() -> EffectiveModel {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codex")));
    let Some(path) = home.map(|home| home.join("config.toml")) else {
        return EffectiveModel::unknown();
    };
    // Only shown to the researcher; an unreadable Codex config means "unknown", and the
    // checker run itself reports any real problem with it.
    let Ok(Some(config)) = crate::util::fs::read_toml::<toml::Table>(&path) else {
        return EffectiveModel::unknown();
    };
    let field = |name: &str| {
        config
            .get(name)
            .and_then(|value| value.as_str())
            .map(str::to_string)
    };
    let model = field("model");
    let source = if model.is_some() {
        ModelSource::BackendDefault(path)
    } else {
        ModelSource::Unknown
    };
    EffectiveModel {
        model,
        effort: field("model_reasoning_effort"),
        source,
    }
}

fn agy_settings_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".gemini/antigravity-cli/settings.json"))
}

/// Default model configured in `~/.gemini/antigravity-cli/settings.json`, if present.
/// Like the Codex config, an unreadable file only means the model is unknown.
pub fn effective_agy_model() -> Option<String> {
    let text = std::fs::read_to_string(agy_settings_path()?).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value["model"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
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
        assert_eq!(selected[0].1.backend, CheckerBackend::Codex);
        assert_eq!(selected[0].1.timeout_min, 15);
    }

    #[test]
    fn policies_count_passing_checkers() {
        assert!(CheckPolicy::All.passes(2, 2));
        assert!(!CheckPolicy::All.passes(1, 2));
        assert!(CheckPolicy::Any.passes(1, 3));
        assert!(CheckPolicy::Majority.passes(2, 3));
        assert!(!CheckPolicy::Majority.passes(1, 2));
    }

    #[test]
    fn configured_checkers_are_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        let toml = "[check]\ncheckers = [\"mine\"]\npolicy = \"any\"\n\n[checkers.mine]\nbackend = \"command\"\ncommand = [\"./check.sh\"]\n";
        std::fs::write(dir.path().join(".rlab/rlab.toml"), toml).unwrap();
        let checks = ProjectChecks::load(dir.path()).unwrap();
        let selected = checks.selected().unwrap();
        assert_eq!(selected[0].0, "mine");
        assert_eq!(selected[0].1.command, vec!["./check.sh"]);
        assert_eq!(checks.check.policy, CheckPolicy::Any);
    }

    #[test]
    fn primary_checker_update_preserves_policy_and_other_checker_settings() {
        let original = "# keep this note\n[check]\ncheckers = [\"codex\"]\npolicy = \"any\"\n\n[checkers.codex]\nrubric = \"research/rubric.md\"\ntimeout_min = 20\n";
        let updated =
            with_primary_checker(original, "codex", CheckerBackend::Claude, Some("fable")).unwrap();
        assert!(updated.contains("# keep this note"));
        assert!(updated.contains("policy = \"any\""));
        assert!(updated.contains("rubric = \"research/rubric.md\""));
        assert!(updated.contains("timeout_min = 20"));
        let checks: ProjectChecks = toml::from_str(&updated).unwrap();
        let selected = checks.selected().unwrap();
        assert_eq!(selected[0].1.backend, CheckerBackend::Claude);
        assert_eq!(selected[0].1.model.as_deref(), Some("fable"));
    }

    #[test]
    fn a_project_model_is_reported_as_the_projects_choice() {
        let checker = CheckerConfig {
            model: Some("gpt-6.1-sol".into()),
            ..CheckerConfig::default()
        };
        let effective = effective_model(&checker);
        assert_eq!(effective.model.as_deref(), Some("gpt-6.1-sol"));
        assert_eq!(effective.source, ModelSource::Project);
    }

    #[test]
    fn saving_the_checker_into_a_broken_file_fails_and_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        let broken = "[agents\nmodel = 1\n";
        std::fs::write(dir.path().join(".rlab/rlab.toml"), broken).unwrap();
        let saved = save_primary_checker(dir.path(), "codex", CheckerBackend::Claude, None);
        assert!(saved.is_err());
        let text = std::fs::read_to_string(dir.path().join(".rlab/rlab.toml")).unwrap();
        assert_eq!(text, broken);
    }
}
