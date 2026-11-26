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
