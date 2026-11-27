//! Studio settings from `research/rlab.toml` (`[agents]`).

use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AgentSettings {
    /// Agents running at once; more are queued.
    #[serde(default = "default_max_sessions")]
    pub max_sessions: usize,
    /// Model for new sessions: an alias such as `opus`, or `default`.
    #[serde(default = "default_model")]
    pub model: String,
    /// Claude Code effort level for new sessions, or `default`.
    #[serde(default = "default_model")]
    pub effort: String,
    /// Claude Code permission mode for new sessions.
    #[serde(default = "default_permission_mode")]
    pub permission_mode: String,
    /// Bill sessions to an API key. The key itself is personal and never in the project.
    #[serde(default)]
    pub use_api_key: bool,
}

fn default_max_sessions() -> usize {
    2
}

fn default_model() -> String {
    "default".to_string()
}

impl Default for AgentSettings {
    fn default() -> Self {
        AgentSettings {
            max_sessions: default_max_sessions(),
            model: default_model(),
            effort: default_model(),
            permission_mode: default_permission_mode(),
            use_api_key: false,
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct File {
    #[serde(default)]
    agents: AgentSettings,
}

pub fn load(root: &Path) -> Result<AgentSettings> {
    let path = root.join("research/rlab.toml");
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let file: File =
                toml::from_str(&text).map_err(|err| Error::from(err).in_file(&path))?;
            Ok(file.agents)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(AgentSettings::default()),
        Err(source) => Err(Error::Io { path, source }),
    }
}

/// Check that `text` is valid TOML before the studio saves it over a settings file.
pub fn validate_toml(text: &str) -> std::result::Result<(), String> {
    text.parse::<toml::Table>()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

/// The researcher's agent preferences, shared by all projects, in
/// `~/.config/rlab/agent.json`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
pub struct AgentPrefs {
    /// `default`, an alias (`opus`, `sonnet`, `haiku`) or a full model id.
    #[serde(default = "default_model")]
    pub model: String,
    /// `default`, or a Claude Code effort level: low, medium, high, xhigh, max.
    #[serde(default = "default_model")]
    pub effort: String,
    /// Claude Code permission mode: acceptEdits, default or plan.
    #[serde(default = "default_permission_mode")]
    pub permission_mode: String,
    /// Bill new sessions to an API key instead of the subscription.
    #[serde(default)]
    pub use_api_key: bool,
    /// Command that prints the API key (Claude Code's `apiKeyHelper`).
    #[serde(default)]
    pub api_key_command: String,
}

fn default_permission_mode() -> String {
    "acceptEdits".to_string()
}

impl Default for AgentPrefs {
    fn default() -> Self {
        AgentPrefs {
            model: default_model(),
            effort: default_model(),
            permission_mode: default_permission_mode(),
            use_api_key: false,
            api_key_command: String::new(),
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
        std::fs::create_dir_all(parent).map_err(|source| Error::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let text =
        serde_json::to_string_pretty(prefs).map_err(|source| Error::Trace { line: 0, source })?;
    std::fs::write(&path, text).map_err(|source| Error::Io { path, source })
}

/// Write the `[agents]` table of `research/rlab.toml`, keeping every other line and
/// comment in the file as it is. These settings are shared with the project.
pub fn save_agents(root: &Path, agents: &AgentSettings) -> Result<()> {
    let path = root.join("research/rlab.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(source) => return Err(Error::Io { path, source }),
    };
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|err: toml_edit::TomlError| Error::Config(format!("{}: {err}", path.display())))?;
    if !document.contains_table("agents") {
        document["agents"] = toml_edit::table();
    }
    let table = &mut document["agents"];
    table["max_sessions"] = toml_edit::value(agents.max_sessions as i64);
    table["model"] = toml_edit::value(agents.model.as_str());
    table["effort"] = toml_edit::value(agents.effort.as_str());
    table["permission_mode"] = toml_edit::value(agents.permission_mode.as_str());
    table["use_api_key"] = toml_edit::value(agents.use_api_key);
    std::fs::write(&path, document.to_string()).map_err(|source| Error::Io { path, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_agents_keeps_comments_and_other_tables() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("research")).unwrap();
        let original =
            "# my notes\n[check]\npolicy = \"all\" # keep\n\n[agents]\nmax_sessions = 2\n";
        std::fs::write(dir.path().join("research/rlab.toml"), original).unwrap();
        let agents = AgentSettings {
            model: "opus".into(),
            effort: "high".into(),
            ..AgentSettings::default()
        };
        save_agents(dir.path(), &agents).unwrap();
        let text = std::fs::read_to_string(dir.path().join("research/rlab.toml")).unwrap();
        assert!(text.contains("# my notes"));
        assert!(text.contains("policy = \"all\" # keep"));
        assert_eq!(load(dir.path()).unwrap(), agents);
    }
}
