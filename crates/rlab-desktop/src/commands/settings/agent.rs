//! The Agent tab: which backend runs the work, models, effort, permissions, the session
//! limit and billing. Project defaults go to `[agents]` in `.rlab/rlab.toml`; the API-key
//! helper command is personal and goes to `~/.config/rlab/agent.json`.

use std::path::Path;

use rlab_core::project::settings::{self, AgentPrefs, AgentSettings};
use rlab_core::types::Model;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::{EffortLevel, PermissionLevel, Places, RunsOn, SettingsChoice, choices, prefs};
use crate::engine::Engine;

/// The most agent sessions the stepper allows at once.
pub const MAX_SESSIONS_LIMIT: u32 = 8;

/// What the Agent tab edits, as the researcher typed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentForm {
    pub runs_on: RunsOn,
    /// A Claude Code alias (`opus`) or a full model ID.
    pub model: String,
    /// Blank uses the ChatGPT account's default.
    pub codex_model: String,
    /// Blank uses Antigravity's default.
    pub agy_model: String,
    pub effort: EffortLevel,
    pub permission_mode: PermissionLevel,
    pub max_sessions: u32,
    pub use_api_key: bool,
    pub api_key_command: String,
}

impl AgentForm {
    pub fn from_settings(shared: &AgentSettings, personal: &AgentPrefs) -> AgentForm {
        AgentForm {
            runs_on: shared.runs_on.into(),
            model: shared.model.as_str().to_string(),
            codex_model: shared.codex_model.clone().unwrap_or_default(),
            agy_model: shared.agy_model.clone().unwrap_or_default(),
            effort: shared.effort.into(),
            permission_mode: shared.permission_mode.into(),
            max_sessions: u32::try_from(shared.max_sessions).unwrap_or(MAX_SESSIONS_LIMIT),
            use_api_key: shared.use_api_key,
            api_key_command: personal.api_key_command.clone(),
        }
    }

    /// The stepper's limit applies to a value the researcher set with it; a larger one
    /// written in the file stays as it is when the form leaves it alone.
    fn max_sessions_for(&self, saved: usize) -> usize {
        let shown = u32::try_from(saved).unwrap_or(MAX_SESSIONS_LIMIT);
        if self.max_sessions == shown {
            return saved;
        }
        self.max_sessions.clamp(1, MAX_SESSIONS_LIMIT) as usize
    }

    /// `shared` with this form's values, keeping what the form does not edit (per-substep
    /// overrides, the lead's models).
    fn apply_to(&self, shared: &AgentSettings) -> AgentSettings {
        let optional = |text: &str| {
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        };
        let mut updated = shared.clone();
        updated.runs_on = self.runs_on.into();
        updated.model = Model::parse(&self.model);
        updated.codex_model = optional(&self.codex_model);
        updated.agy_model = optional(&self.agy_model);
        updated.effort = self.effort.into();
        updated.permission_mode = self.permission_mode.into();
        updated.max_sessions = self.max_sessions_for(shared.max_sessions);
        updated.use_api_key = self.use_api_key;
        updated
    }
}

/// What is wrong with a form, field by field; every field `None` means it can be saved.
#[derive(Debug, Clone, Default, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentProblems {
    pub model: Option<String>,
    pub api_key_command: Option<String>,
}

impl AgentProblems {
    fn first(&self) -> Option<&String> {
        self.model.as_ref().or(self.api_key_command.as_ref())
    }
}

pub fn check(form: &AgentForm) -> AgentProblems {
    let model = form
        .model
        .trim()
        .is_empty()
        .then(|| "Enter a model alias or model ID.".to_string());
    let api_key_command = (form.use_api_key && form.api_key_command.trim().is_empty())
        .then(|| "Set a personal API-key helper command before selecting API billing.".to_string());
    AgentProblems {
        model,
        api_key_command,
    }
}

/// The tab's choices, which do not depend on the project.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentChoices {
    pub backends: Vec<SettingsChoice<RunsOn>>,
    pub claude_models: Vec<SettingsChoice<String>>,
    pub efforts: Vec<SettingsChoice<EffortLevel>>,
    pub permissions: Vec<SettingsChoice<PermissionLevel>>,
    pub max_sessions: u32,
}

pub fn agent_choices() -> AgentChoices {
    AgentChoices {
        backends: choices::backends(),
        claude_models: choices::claude_models(),
        efforts: choices::efforts(),
        permissions: choices::permissions(),
        max_sessions: MAX_SESSIONS_LIMIT,
    }
}

/// Save the shared `[agents]` table, then the personal billing preferences, in that
/// order (as the studio did). The file is read again first: if it cannot be read, saving
/// defaults over it would wipe the researcher's settings.
pub fn save(places: &Places, form: &AgentForm) -> Result<String, String> {
    let root = places.require_project()?;
    let shared = settings::load(root).map_err(|err| {
        format!("Not saved, so the file is not overwritten with defaults. Cannot read the agent settings: {err}")
    })?;
    if let Some(problem) = check(form).first() {
        return Err(problem.clone());
    }
    // Checked before anything is written, so a damaged personal file never leaves the
    // save half done.
    prefs::read(places).map_err(|err| format!("Not saved. {err}"))?;
    settings::save_agents(root, &form.apply_to(&shared)).map_err(|err| err.to_string())?;
    save_personal(places.prefs.as_deref(), form)
        .map_err(|err| format!("Project settings saved, but personal settings failed: {err}"))?;
    Ok("Saved. New agent sessions will use these settings.".into())
}

fn save_personal(prefs: Option<&Path>, form: &AgentForm) -> Result<(), String> {
    let path = prefs.ok_or("HOME is not set, so there is no personal settings folder.")?;
    let mut personal = prefs::read_from(path)?;
    personal.use_api_key = form.use_api_key;
    personal.api_key_command = form.api_key_command.trim().to_string();
    settings::save_prefs_to(path, &personal).map_err(|err| err.to_string())
}

/// What is wrong with the form, field by field, for showing as the researcher types.
#[tauri::command]
#[specta::specta]
pub async fn settings_check_agent(form: AgentForm) -> Result<AgentProblems, String> {
    Ok(check(&form))
}

#[tauri::command]
#[specta::specta]
pub async fn settings_save_agent(
    engine: State<'_, Engine>,
    form: AgentForm,
) -> Result<String, String> {
    let places = super::places(&engine).await?;
    let message = super::blocking(move || save(&places, &form)).await?;
    super::announce(&engine).await?;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::testing::Fixture;

    fn form() -> AgentForm {
        AgentForm::from_settings(&AgentSettings::default(), &AgentPrefs::default())
    }

    #[test]
    fn a_blank_model_and_api_billing_without_a_helper_are_problems() {
        let mut form = form();
        assert_eq!(check(&form), AgentProblems::default());
        form.model = "  ".into();
        form.use_api_key = true;
        let problems = check(&form);
        assert_eq!(
            problems.model.as_deref(),
            Some("Enter a model alias or model ID.")
        );
        assert!(problems.api_key_command.unwrap().contains("helper command"));
    }

    #[test]
    fn saving_writes_agents_and_keeps_other_tables_and_overrides() {
        let fixture = Fixture::new(
            "# my notes\n[agents]\nmodel = \"opus\"\n\n[agents.substeps]\ne0001 = \"codex\"\n\n[check]\nenabled = false\n",
        );
        let mut form = form();
        form.runs_on = RunsOn::Codex;
        form.model = "sonnet".into();
        form.codex_model = " gpt-x ".into();
        form.max_sessions = 40;
        let message = save(&fixture.places, &form).unwrap();
        assert!(message.starts_with("Saved."));
        let saved = settings::load(fixture.root()).unwrap();
        assert_eq!(saved.runs_on, rlab_core::types::AgentBackend::Codex);
        assert_eq!(saved.model, Model::Sonnet);
        assert_eq!(saved.codex_model.as_deref(), Some("gpt-x"));
        assert_eq!(saved.max_sessions, MAX_SESSIONS_LIMIT as usize);
        assert_eq!(saved.substeps.len(), 1);
        let text = fixture.config();
        assert!(text.contains("# my notes"));
        assert!(text.contains("enabled = false"));
    }

    #[test]
    fn a_session_limit_above_the_stepper_is_kept_unless_changed() {
        let fixture = Fixture::new("[agents]\nmax_sessions = 12\n");
        let shared = settings::load(fixture.root()).unwrap();
        let mut form = AgentForm::from_settings(&shared, &AgentPrefs::default());
        assert_eq!(form.max_sessions, 12);
        form.model = "sonnet".into();
        save(&fixture.places, &form).unwrap();
        assert_eq!(settings::load(fixture.root()).unwrap().max_sessions, 12);
        form.max_sessions = 13;
        save(&fixture.places, &form).unwrap();
        assert_eq!(settings::load(fixture.root()).unwrap().max_sessions, 8);
    }

    #[test]
    fn the_helper_command_is_saved_personally_not_in_the_project() {
        let fixture = Fixture::new("");
        let mut form = form();
        form.use_api_key = true;
        form.api_key_command = "pass show anthropic".into();
        save(&fixture.places, &form).unwrap();
        let personal = settings::load_prefs_from(fixture.places.prefs.as_deref().unwrap());
        assert!(personal.use_api_key);
        assert_eq!(personal.api_key_command, "pass show anthropic");
        assert!(!fixture.config().contains("pass show"));
    }

    #[test]
    fn an_unreadable_config_is_not_overwritten() {
        let fixture = Fixture::new("[agents\nbroken");
        let error = save(&fixture.places, &form()).unwrap_err();
        assert!(error.starts_with("Not saved, so the file is not overwritten"));
        assert_eq!(fixture.config(), "[agents\nbroken");
    }

    #[test]
    fn a_damaged_personal_file_stops_the_save_before_anything_is_written() {
        let fixture = Fixture::new("[agents]\nmodel = \"opus\"\n");
        let path = fixture.places.prefs.clone().unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{\"mcp_servers\": {").unwrap();
        let mut form = form();
        form.model = "sonnet".into();
        let error = save(&fixture.places, &form).unwrap_err();
        assert!(error.starts_with("Not saved."), "{error}");
        assert_eq!(fixture.config(), "[agents]\nmodel = \"opus\"\n");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"mcp_servers\": {"
        );
    }

    #[test]
    fn an_invalid_form_saves_nothing() {
        let fixture = Fixture::new("");
        let mut form = form();
        form.model = String::new();
        assert!(save(&fixture.places, &form).is_err());
        assert_eq!(fixture.config(), "");
    }

    #[test]
    fn without_a_project_there_is_nothing_to_save() {
        let mut fixture = Fixture::new("");
        fixture.places.project = None;
        assert_eq!(
            save(&fixture.places, &form()).unwrap_err(),
            "Open a research project first."
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_personal_failure_says_the_project_part_was_saved() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = Fixture::new("");
        // The personal folder can be read but not written.
        let folder = fixture.places.prefs.as_deref().unwrap().parent().unwrap();
        std::fs::create_dir_all(folder).unwrap();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        let error = save(&fixture.places, &form()).unwrap_err();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            error.starts_with("Project settings saved, but personal settings failed"),
            "{error}"
        );
        assert!(fixture.config().contains("[agents]"));
    }
}
