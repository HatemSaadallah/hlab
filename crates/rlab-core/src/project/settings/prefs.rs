//! The researcher's personal agent preferences, shared by all projects, in
//! `~/.config/rlab/agent.json`.

use std::collections::BTreeMap;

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
}
