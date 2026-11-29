//! Writing single tables of `.rlab/rlab.toml`, keeping every other line and comment.
//! A file Assay cannot read or parse is an error: rewriting it from defaults would wipe
//! the researcher's settings.

use std::path::Path;

use crate::error::{Error, Result};
use crate::types::AgentBackend;

use super::{AgentSettings, GitSettings, LeadModels};

/// Change one table of `.rlab/rlab.toml`, keeping every other line and comment.
pub(crate) fn edit_table(
    root: &Path,
    name: &str,
    edit: impl FnOnce(&mut toml_edit::Item),
) -> Result<()> {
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

/// Set `key` to a trimmed, non-empty `value`, or remove it.
fn set_optional(table: &mut toml_edit::Table, key: &str, value: Option<&str>) {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            table[key] = toml_edit::value(value);
        }
        None => {
            table.remove(key);
        }
    }
}

/// Turn the independent check on or off for the project (`[check] enabled`).
pub fn save_checks_enabled(root: &Path, enabled: bool) -> Result<()> {
    edit_table(root, "check", |table| {
        table["enabled"] = toml_edit::value(enabled);
    })
}

/// Whether full runs need a passing plan review first.
pub fn save_plan_review(root: &Path, on: bool) -> Result<()> {
    edit_table(root, "check", |table| {
        table["plan_review"] = toml_edit::value(on);
    })
}

pub fn save_git(root: &Path, git: &GitSettings) -> Result<()> {
    edit_table(root, "git", |table| {
        table["auto_commit"] = toml_edit::value(git.auto_commit);
        table["auto_push"] = toml_edit::value(git.auto_push);
    })
}

/// Write the shared `[agents]` settings. Per-substep overrides and the lead's models
/// are their own subtables and are left as they are.
pub fn save_agents(root: &Path, agents: &AgentSettings) -> Result<()> {
    edit_table(root, "agents", |table| {
        table["runs_on"] = toml_edit::value(agents.runs_on.as_str());
        if let Some(table) = table.as_table_mut() {
            set_optional(table, "codex_model", agents.codex_model.as_deref());
            set_optional(table, "agy_model", agents.agy_model.as_deref());
        }
        table["max_sessions"] = toml_edit::value(agents.max_sessions as i64);
        table["model"] = toml_edit::value(agents.model.as_str());
        table["effort"] = toml_edit::value(agents.effort.as_str());
        table["permission_mode"] = toml_edit::value(agents.permission_mode.flag());
        table["use_api_key"] = toml_edit::value(agents.use_api_key);
    })
}

/// Write the lead's own models (`[agents.lead]`), removing the table when none is set.
pub fn save_lead_models(root: &Path, lead: &LeadModels) -> Result<()> {
    edit_table(root, "agents", |agents| {
        let Some(agents_table) = agents.as_table_mut() else {
            return;
        };
        if *lead == LeadModels::default() {
            agents_table.remove("lead");
            return;
        }
        if !agents_table.contains_table("lead") {
            agents_table.insert("lead", toml_edit::table());
        }
        let Some(table) = agents_table["lead"].as_table_mut() else {
            return;
        };
        let claude = lead.model.as_ref().map(|model| model.as_str());
        set_optional(table, "model", claude);
        set_optional(table, "codex_model", lead.codex_model.as_deref());
        set_optional(table, "agy_model", lead.agy_model.as_deref());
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
    use crate::project::settings::load;
    use crate::types::{Effort, Model};

    fn project_with(text: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        std::fs::write(dir.path().join(".rlab/rlab.toml"), text).unwrap();
        dir
    }

    #[test]
    fn saving_agents_keeps_comments_and_other_tables() {
        let dir = project_with(
            "# my notes\n[check]\npolicy = \"all\" # keep\n\n[agents]\nmax_sessions = 2\n",
        );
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
    fn saving_into_an_unparseable_file_fails_and_leaves_it_alone() {
        let broken = "[agents\nmodel = \"opus\"\n";
        let dir = project_with(broken);
        assert!(save_agents(dir.path(), &AgentSettings::default()).is_err());
        let text = std::fs::read_to_string(dir.path().join(".rlab/rlab.toml")).unwrap();
        assert_eq!(text, broken);
    }

    #[test]
    fn codex_backend_and_per_substep_overrides_round_trip() {
        let dir = project_with("# header\n");
        let mut agents = AgentSettings {
            runs_on: AgentBackend::Codex,
            codex_model: Some("gpt-6.1-sol".into()),
            ..AgentSettings::default()
        };
        save_agents(dir.path(), &agents).unwrap();
        save_substep_backend(dir.path(), "e0001-prep", Some(AgentBackend::Claude)).unwrap();

        let loaded = load(dir.path()).unwrap();
        assert_eq!(loaded.runs_on, AgentBackend::Codex);
        assert_eq!(loaded.codex_model.as_deref(), Some("gpt-6.1-sol"));
        assert_eq!(loaded.backend_for("e0001-prep"), AgentBackend::Claude);
        assert_eq!(loaded.backend_for("e0002-train"), AgentBackend::Codex);

        save_substep_backend(dir.path(), "e0001-prep", None).unwrap();
        agents.substeps.clear();
        assert_eq!(load(dir.path()).unwrap(), agents);
        let raw = std::fs::read_to_string(dir.path().join(".rlab/rlab.toml")).unwrap();
        assert!(raw.contains("# header"));
    }

    #[test]
    fn agy_backend_and_model_round_trip() {
        let dir = project_with("");
        let agents = AgentSettings {
            runs_on: AgentBackend::Agy,
            agy_model: Some("gemini-4-neon-high".into()),
            ..AgentSettings::default()
        };
        save_agents(dir.path(), &agents).unwrap();
        let loaded = load(dir.path()).unwrap();
        assert_eq!(loaded.runs_on, AgentBackend::Agy);
        assert_eq!(loaded.agy_model.as_deref(), Some("gemini-4-neon-high"));
    }

    #[test]
    fn lead_models_are_kept_apart_from_the_work_model() {
        let dir = project_with("[agents]\nmodel = \"sonnet\"\n");
        let lead = LeadModels {
            model: Some(Model::Opus),
            codex_model: Some("gpt-6.1-sol".into()),
            agy_model: None,
        };
        save_lead_models(dir.path(), &lead).unwrap();
        let loaded = load(dir.path()).unwrap();
        assert_eq!(loaded.model, Model::Sonnet);
        assert_eq!(loaded.lead, lead);

        save_lead_models(dir.path(), &LeadModels::default()).unwrap();
        let raw = std::fs::read_to_string(dir.path().join(".rlab/rlab.toml")).unwrap();
        assert!(!raw.contains("[agents.lead]"));
    }
}
