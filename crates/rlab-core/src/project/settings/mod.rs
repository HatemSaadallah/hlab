//! Studio settings from `research/rlab.toml` (`[agents]`).

use std::{collections::BTreeMap, path::Path};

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
}

impl AgentSettings {
    /// The backend configured for `card_id`, honouring any per-substep override.
    pub fn backend_for(&self, card_id: &str) -> AgentBackend {
        self.substeps
            .get(card_id)
            .copied()
            .unwrap_or(self.runs_on)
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

/// `[git]` in `research/rlab.toml`: what rlab commits and pushes on its own.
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
            "[project] in research/rlab.toml must be a table".into(),
        ));
    };
    let Some(name) = project.get("name") else {
        return Ok(None);
    };
    let Some(name) = name.as_str() else {
        return Err(Error::Config(
            "[project].name in research/rlab.toml must be a string".into(),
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

/// The researcher's agent preferences, shared by all projects, in
/// `~/.config/rlab/agent.json`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
pub struct AgentPrefs {
    #[serde(default)]
    pub model: Model,
    #[serde(default)]
    pub effort: Effort,
    #[serde(default)]
    pub permission_mode: PermissionMode,
    /// Bill new sessions to an API key instead of the subscription.
    #[serde(default)]
    pub use_api_key: bool,
    /// Command that prints the API key (Claude Code's `apiKeyHelper`).
    #[serde(default)]
    pub api_key_command: String,
    /// Additional Claude Code MCP servers, merged with rlab's session-specific server.
    #[serde(default)]
    pub mcp_servers: BTreeMap<String, serde_json::Value>,
}

impl Default for AgentPrefs {
    fn default() -> Self {
        AgentPrefs {
            model: Model::Default,
            effort: Effort::Default,
            permission_mode: PermissionMode::AcceptEdits,
            use_api_key: false,
            api_key_command: String::new(),
            mcp_servers: BTreeMap::new(),
        }
    }
}

pub fn prefs_path() -> Option<std::path::PathBuf> {
    crate::project::rules::global_dir()
        .and_then(|rules| rules.parent().map(|dir| dir.join("agent.json")))
}

pub fn load_prefs() -> AgentPrefs {
    prefs_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_prefs(prefs: &AgentPrefs) -> Result<()> {
    let path = prefs_path().ok_or_else(|| Error::Config("HOME is not set".to_string()))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(Error::io(&parent))?;
    }
    let text =
        serde_json::to_string_pretty(prefs).map_err(|source| Error::Trace { line: 0, source })?;
    crate::util::fs::write_atomic(&path, text)
}

/// Write the `[agents]` table of `research/rlab.toml`, keeping every other line and
/// comment in the file as it is. These settings are shared with the project.
/// Change one table of `research/rlab.toml`, keeping every other line and comment.
fn edit_table(root: &Path, name: &str, edit: impl FnOnce(&mut toml_edit::Item)) -> Result<()> {
    let path = crate::project::layout::config_path(root);
    let text = crate::util::fs::read_optional(&path)?.unwrap_or_default();
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|err: toml_edit::TomlError| Error::Config(format!("{}: {err}", path.display())))?;
    if !document.contains_table(name) {
        document[name] = toml_edit::table();
    }
    edit(&mut document[name]);
    crate::util::fs::write_atomic(&path, document.to_string())
}

/// Turn the independent check on or off for the project (`[check] enabled`).
pub fn save_checks_enabled(root: &Path, enabled: bool) -> Result<()> {
    edit_table(root, "check", |table| {
        table["enabled"] = toml_edit::value(enabled);
    })
}

pub fn save_git(root: &Path, git: &GitSettings) -> Result<()> {
    edit_table(root, "git", |table| {
        table["auto_commit"] = toml_edit::value(git.auto_commit);
        table["auto_push"] = toml_edit::value(git.auto_push);
    })
}

pub fn save_agents(root: &Path, agents: &AgentSettings) -> Result<()> {
    edit_table(root, "agents", |table| {
        table["runs_on"] = toml_edit::value(agents.runs_on.as_str());
        if let Some(table) = table.as_table_mut() {
            match agents
                .codex_model
                .as_deref()
                .map(str::trim)
                .filter(|model| !model.is_empty())
            {
                Some(model) => {
                    table["codex_model"] = toml_edit::value(model);
                }
                None => {
                    table.remove("codex_model");
                }
            }
            match agents
                .agy_model
                .as_deref()
                .map(str::trim)
                .filter(|model| !model.is_empty())
            {
                Some(model) => {
                    table["agy_model"] = toml_edit::value(model);
                }
                None => {
                    table.remove("agy_model");
                }
            }
        }
        table["max_sessions"] = toml_edit::value(agents.max_sessions as i64);
        table["model"] = toml_edit::value(agents.model.as_str());
        table["effort"] = toml_edit::value(agents.effort.as_str());
        table["permission_mode"] = toml_edit::value(agents.permission_mode.flag());
        table["use_api_key"] = toml_edit::value(agents.use_api_key);
    })
}

/// Set or clear a per-substep backend override in `[agents.substeps]`.
pub fn save_substep_backend(
    root: &Path,
    card_id: &str,
    backend: Option<AgentBackend>,
) -> Result<()> {
    edit_table(root, "agents", |agents| {
        let Some(agents_table) = agents.as_table_mut() else {
            return;
        };
        match backend {
            Some(backend) => {
                if !agents_table.contains_key("substeps") {
                    agents_table.insert("substeps", toml_edit::table());
                }
                if let Some(substeps) = agents_table["substeps"].as_table_mut() {
                    substeps[card_id] = toml_edit::value(backend.as_str());
                }
            }
            None => {
                let empty = if let Some(substeps) = agents_table
                    .get_mut("substeps")
                    .and_then(toml_edit::Item::as_table_mut)
                {
                    substeps.remove(card_id);
                    substeps.is_empty()
                } else {
                    false
                };
                if empty {
                    agents_table.remove("substeps");
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_agents_keeps_comments_and_other_tables() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        let original =
            "# my notes\n[check]\npolicy = \"all\" # keep\n\n[agents]\nmax_sessions = 2\n";
        std::fs::write(dir.path().join(".rlab/rlab.toml"), original).unwrap();
        let agents = AgentSettings {
            model: Model::Opus,
            effort: Effort::High,
            ..AgentSettings::default()
        };
        save_agents(dir.path(), &agents).unwrap();
        let text = std::fs::read_to_string(dir.path().join(".rlab/rlab.toml")).unwrap();
        assert!(text.contains("# my notes"));
        assert!(text.contains("policy = \"all\" # keep"));
        assert_eq!(load(dir.path()).unwrap(), agents);
    }

    #[test]
    fn personal_mcp_settings_round_trip_and_default_when_absent() {
        let legacy: AgentPrefs = serde_json::from_str(r#"{"model":"opus"}"#).unwrap();
        assert!(legacy.mcp_servers.is_empty());

        let mut prefs = AgentPrefs::default();
        prefs.mcp_servers.insert(
            "filesystem".into(),
            serde_json::json!({ "command": "node", "args": ["server.js"] }),
        );
        let encoded = serde_json::to_string(&prefs).unwrap();
        let decoded: AgentPrefs = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, prefs);
    }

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
    fn codex_backend_and_per_substep_overrides_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        std::fs::write(dir.path().join(".rlab/rlab.toml"), "# header\n").unwrap();
        let mut agents = AgentSettings {
            runs_on: crate::types::AgentBackend::Codex,
            codex_model: Some("gpt-6.1-sol".into()),
            ..AgentSettings::default()
        };
        save_agents(dir.path(), &agents).unwrap();
        save_substep_backend(
            dir.path(),
            "e0001-prep",
            Some(crate::types::AgentBackend::Claude),
        )
        .unwrap();

        let loaded = load(dir.path()).unwrap();
        assert_eq!(loaded.runs_on, crate::types::AgentBackend::Codex);
        assert_eq!(loaded.codex_model.as_deref(), Some("gpt-6.1-sol"));
        assert_eq!(
            loaded.backend_for("e0001-prep"),
            crate::types::AgentBackend::Claude
        );
        assert_eq!(
            loaded.backend_for("e0002-train"),
            crate::types::AgentBackend::Codex
        );

        save_substep_backend(dir.path(), "e0001-prep", None).unwrap();
        agents.substeps.clear();
        let cleared = load(dir.path()).unwrap();
        assert_eq!(cleared, agents);
        let raw = std::fs::read_to_string(dir.path().join(".rlab/rlab.toml")).unwrap();
        assert!(raw.contains("# header"));
    }

    #[test]
    fn agy_backend_and_model_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        let agents = AgentSettings {
            runs_on: crate::types::AgentBackend::Agy,
            agy_model: Some("gemini-4-neon-high".into()),
            ..AgentSettings::default()
        };
        save_agents(dir.path(), &agents).unwrap();
        let loaded = load(dir.path()).unwrap();
        assert_eq!(loaded.runs_on, crate::types::AgentBackend::Agy);
        assert_eq!(loaded.agy_model.as_deref(), Some("gemini-4-neon-high"));
    }
}
