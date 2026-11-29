//! Studio settings from `.rlab/rlab.toml` (`[agents]`, `[git]`), the researcher's
//! personal preferences (`prefs`), and writing single tables back (`save`).

mod prefs;
mod save;

pub use prefs::{
    AgentPrefs, FileOpener, HfRules, UpdatePrefs, load_prefs, load_prefs_from, prefs_path,
    save_prefs, save_prefs_to,
};
pub(crate) use save::edit_table;
pub use save::{
    save_agents, save_checks_enabled, save_git, save_lead_models, save_plan_review,
    save_substep_backend,
};

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::types::{AgentBackend, Effort, Model, PermissionMode};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AgentSettings {
    /// Which coding agent runs substep work and leads the project by default.
    #[serde(default)]
    pub runs_on: AgentBackend,
    /// Optional Codex model ID; blank uses the account's default model.
    #[serde(default)]
    pub codex_model: Option<String>,
    /// Optional AGY model ID; blank uses Antigravity CLI's default model.
    #[serde(default)]
    pub agy_model: Option<String>,
    /// Per-card/substep backend overrides (`[agents.substeps]`).
    #[serde(default)]
    pub substeps: BTreeMap<String, AgentBackend>,
    /// Agents running at once; more are queued.
    #[serde(default = "default_max_sessions")]
    pub max_sessions: usize,
    /// Model for new sessions: a Claude Code alias such as `fable`, or a model ID.
    #[serde(default)]
    pub model: Model,
    /// Claude Code effort level for new sessions.
    #[serde(default)]
    pub effort: Effort,
    /// Claude Code permission mode for new sessions.
    #[serde(default)]
    pub permission_mode: PermissionMode,
    /// Bill sessions to an API key. The key itself is personal and never in the project.
    #[serde(default)]
    pub use_api_key: bool,
    /// The project lead's own models (`[agents.lead]`); unset ones use the work models.
    #[serde(default)]
    pub lead: LeadModels,
}

/// Models for the project lead, one per backend, so changing the lead's model does not
/// change the model substeps run on.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct LeadModels {
    #[serde(default)]
    pub model: Option<Model>,
    #[serde(default)]
    pub codex_model: Option<String>,
    #[serde(default)]
    pub agy_model: Option<String>,
}

impl AgentSettings {
    /// The backend configured for `card_id`, honouring any per-substep override.
    pub fn backend_for(&self, card_id: &str) -> AgentBackend {
        self.substeps.get(card_id).copied().unwrap_or(self.runs_on)
    }

    /// The Claude model for `agent_id`: the lead's own model for the lead, else the
    /// shared work model.
    pub fn claude_model_for(&self, agent_id: &str) -> Model {
        let lead = (agent_id == crate::agent::LEAD_ID)
            .then(|| self.lead.model.clone())
            .flatten();
        lead.unwrap_or_else(|| self.model.clone())
    }

    /// The Codex model id for `agent_id`, if one is set (blank means the account default).
    pub fn codex_model_for(&self, agent_id: &str) -> Option<String> {
        let lead = (agent_id == crate::agent::LEAD_ID)
            .then(|| self.lead.codex_model.clone())
            .flatten();
        lead.or_else(|| self.codex_model.clone())
    }

    /// The AGY model id for `agent_id`, if one is set (blank means AGY's default).
    pub fn agy_model_for(&self, agent_id: &str) -> Option<String> {
        let lead = (agent_id == crate::agent::LEAD_ID)
            .then(|| self.lead.agy_model.clone())
            .flatten();
        lead.or_else(|| self.agy_model.clone())
    }
}

fn default_max_sessions() -> usize {
    2
}

impl Default for AgentSettings {
    fn default() -> Self {
        AgentSettings {
            runs_on: AgentBackend::default(),
            codex_model: None,
            agy_model: None,
            substeps: BTreeMap::new(),
            max_sessions: default_max_sessions(),
            model: Model::Default,
            effort: Effort::Default,
            permission_mode: PermissionMode::AcceptEdits,
            use_api_key: false,
            lead: LeadModels::default(),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct File {
    #[serde(default)]
    agents: AgentSettings,
    #[serde(default)]
    git: GitSettings,
}

/// `[git]` in `.rlab/rlab.toml`: what Assay commits and pushes on its own.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GitSettings {
    /// Commit a substep's files when it passes its check.
    #[serde(default = "default_true")]
    pub auto_commit: bool,
    /// Push after each automatic commit.
    #[serde(default)]
    pub auto_push: bool,
}

fn default_true() -> bool {
    true
}

impl Default for GitSettings {
    fn default() -> Self {
        GitSettings {
            auto_commit: true,
            auto_push: false,
        }
    }
}

pub fn load_git(root: &Path) -> Result<GitSettings> {
    let path = crate::project::layout::config_path(root);
    Ok(crate::util::fs::read_toml::<File>(&path)?
        .map(|file| file.git)
        .unwrap_or_default())
}

pub fn load(root: &Path) -> Result<AgentSettings> {
    let path = crate::project::layout::config_path(root);
    match crate::util::fs::read_toml::<File>(&path)? {
        Some(file) => Ok(file.agents),
        None => Ok(AgentSettings::default()),
    }
}

/// Check that `text` is valid TOML before the studio saves it over a settings file.
pub fn validate_toml(text: &str) -> std::result::Result<(), String> {
    text.parse::<toml::Table>()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

pub fn project_name(root: &Path) -> Result<Option<String>> {
    let path = crate::project::layout::config_path(root);
    let Some(text) = crate::util::fs::read_optional(&path)? else {
        return Ok(None);
    };
    let document: toml::Value =
        toml::from_str(&text).map_err(|err| Error::from(err).in_file(&path))?;
    let Some(project) = document.get("project") else {
        return Ok(None);
    };
    let Some(project) = project.as_table() else {
        return Err(Error::Config(
            "[project] in .rlab/rlab.toml must be a table".into(),
        ));
    };
    let Some(name) = project.get("name") else {
        return Ok(None);
    };
    let Some(name) = name.as_str() else {
        return Err(Error::Config(
            "[project].name in .rlab/rlab.toml must be a string".into(),
        ));
    };
    let name = name.trim();
    Ok((!name.is_empty()).then(|| name.to_string()))
}

pub fn with_project_name(text: &str, name: &str) -> std::result::Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Project name cannot be empty.".into());
    }
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|err: toml_edit::TomlError| format!("Invalid TOML: {err}"))?;
    if document.get("project").is_none() {
        document["project"] = toml_edit::table();
    }
    let project = document["project"]
        .as_table_mut()
        .ok_or_else(|| "[project] must be a TOML table.".to_string())?;
    project["name"] = toml_edit::value(name);
    Ok(document.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_name_round_trips_without_rewriting_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        let original = "# keep this note\n[agents]\nmodel = \"fable\"\n";
        let updated = with_project_name(original, "My Research").unwrap();
        assert!(updated.contains("# keep this note"));
        assert!(updated.contains("model = \"fable\""));
        std::fs::write(dir.path().join(".rlab/rlab.toml"), updated).unwrap();
        assert_eq!(
            project_name(dir.path()).unwrap().as_deref(),
            Some("My Research")
        );
    }

    #[test]
    fn project_name_rejects_empty_values() {
        assert!(with_project_name("[agents]\n", "  ").is_err());
    }

    #[test]
    fn the_lead_uses_its_own_model_and_substeps_use_the_work_model() {
        let agents = AgentSettings {
            model: Model::Sonnet,
            lead: LeadModels {
                model: Some(Model::Opus),
                ..LeadModels::default()
            },
            ..AgentSettings::default()
        };
        assert_eq!(agents.claude_model_for(crate::agent::LEAD_ID), Model::Opus);
        assert_eq!(agents.claude_model_for("e0001-data"), Model::Sonnet);
        assert_eq!(agents.codex_model_for(crate::agent::LEAD_ID), None);
    }
}
