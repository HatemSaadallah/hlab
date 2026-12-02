//! How a Claude Code session (an agent or the checker) receives its role's skills.

use serde_json::{Value, json};

use super::SessionSkills;

impl SessionSkills {
    /// Give Claude Code exactly the role's skills: their folder as a session-only
    /// plugin (the returned `--plugin-dir`), with the installed packs switched off and
    /// the personal and project skills hidden in `settings`, as the folder carries the
    /// chosen ones. Nothing is written to the researcher's own Claude settings:
    /// `--settings` lasts for the session.
    pub fn claude_args(&self, settings: &mut Value) -> Vec<String> {
        if !self.claude_plugins_off.is_empty() {
            let off: serde_json::Map<String, Value> = self
                .claude_plugins_off
                .iter()
                .map(|key| (key.clone(), Value::Bool(false)))
                .collect();
            settings["enabledPlugins"] = Value::Object(off);
        }
        if !self.claude_skills_hidden.is_empty() {
            let hidden: serde_json::Map<String, Value> = self
                .claude_skills_hidden
                .iter()
                .map(|name| (name.clone(), json!("off")))
                .collect();
            settings["skillOverrides"] = Value::Object(hidden);
        }
        match self.plugin_dir() {
            Some(dir) => vec!["--plugin-dir".to_string(), dir.display().to_string()],
            None => Vec::new(),
        }
    }
}
