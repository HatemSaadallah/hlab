//! The researcher's personal agent preferences, shared by all projects, in
//! `~/.config/rlab/agent.json`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::types::{Effort, Model, PermissionMode};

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
    /// Additional Claude Code MCP servers, merged with Assay's session-specific server.
    #[serde(default)]
    pub mcp_servers: BTreeMap<String, serde_json::Value>,
    /// Whether the desktop app looks for and installs new versions.
    #[serde(default)]
    pub updates: UpdatePrefs,
    /// What opens a file from the desktop app: the last choice made there.
    #[serde(default)]
    pub file_opener: FileOpener,
    /// Spending rules for jobs on Hugging Face.
    #[serde(default)]
    pub hugging_face: HfRules,
}

/// How Assay spends on Hugging Face Jobs: the hardware it picks when an agent names none,
/// the estimate above which it asks the researcher first, and the cost at which it stops
/// a run.
#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
pub struct HfRules {
    #[serde(default = "default_flavor")]
    pub default_flavor: String,
    #[serde(default = "default_ask_above")]
    pub ask_above_usd: f64,
    #[serde(default = "default_stop_at")]
    pub stop_at_usd: f64,
}

impl Default for HfRules {
    fn default() -> Self {
        HfRules {
            default_flavor: default_flavor(),
            ask_above_usd: default_ask_above(),
            stop_at_usd: default_stop_at(),
        }
    }
}

fn default_flavor() -> String {
    "a10g-small".to_string()
}

fn default_ask_above() -> f64 {
    10.0
}

fn default_stop_at() -> f64 {
    25.0
}

/// What opens a file the desktop app shows: an editor, or the system's default app.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileOpener {
    #[default]
    VsCode,
    Cursor,
    DefaultApp,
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
            updates: UpdatePrefs::default(),
            file_opener: FileOpener::default(),
            hugging_face: HfRules::default(),
        }
    }
}

/// The desktop app's update switches (Settings → Updates). Both are on unless the
/// researcher turns them off; a file written before they existed reads as both on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct UpdatePrefs {
    /// Look for a new version at startup and every few hours.
    #[serde(default = "switched_on")]
    pub check: bool,
    /// Download a new version and install it when no agent is working, or on quit.
    #[serde(default = "switched_on")]
    pub install_automatically: bool,
}

impl Default for UpdatePrefs {
    fn default() -> Self {
        UpdatePrefs {
            check: true,
            install_automatically: true,
        }
    }
}

fn switched_on() -> bool {
    true
}

pub fn prefs_path() -> Option<std::path::PathBuf> {
    crate::project::rules::global_dir()
        .and_then(|rules| rules.parent().map(|dir| dir.join("agent.json")))
}

pub fn load_prefs() -> AgentPrefs {
    prefs_path()
        .map(|path| load_prefs_from(&path))
        .unwrap_or_default()
}

/// The preferences in `path`; a missing or unreadable file gives the defaults.
pub fn load_prefs_from(path: &Path) -> AgentPrefs {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_prefs(prefs: &AgentPrefs) -> Result<()> {
    let path = prefs_path().ok_or_else(|| Error::Config("HOME is not set".to_string()))?;
    save_prefs_to(&path, prefs)
}

pub fn save_prefs_to(path: &Path, prefs: &AgentPrefs) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(Error::io(&parent))?;
    }
    let text =
        serde_json::to_string_pretty(prefs).map_err(|source| Error::Trace { line: 0, source })?;
    crate::util::fs::write_atomic(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn update_switches_are_on_when_missing_and_keep_what_was_saved() {
        let legacy: AgentPrefs = serde_json::from_str(r#"{"model":"opus"}"#).unwrap();
        assert_eq!(legacy.updates, UpdatePrefs::default());
        assert!(legacy.updates.check && legacy.updates.install_automatically);
        let partial: AgentPrefs =
            serde_json::from_str(r#"{"updates":{"install_automatically":false}}"#).unwrap();
        assert!(partial.updates.check);
        assert!(!partial.updates.install_automatically);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.json");
        let prefs = AgentPrefs {
            updates: UpdatePrefs {
                check: false,
                install_automatically: false,
            },
            ..AgentPrefs::default()
        };
        save_prefs_to(&path, &prefs).unwrap();
        assert_eq!(load_prefs_from(&path).updates, prefs.updates);
    }

    #[test]
    fn prefs_saved_to_a_path_load_back_and_a_missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rlab/agent.json");
        assert_eq!(load_prefs_from(&path), AgentPrefs::default());
        let prefs = AgentPrefs {
            use_api_key: true,
            api_key_command: "pass show anthropic".into(),
            ..AgentPrefs::default()
        };
        save_prefs_to(&path, &prefs).unwrap();
        assert_eq!(load_prefs_from(&path), prefs);
    }
}
