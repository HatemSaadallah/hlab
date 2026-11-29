//! Everything the dialog shows when it opens, read from disk in one go, and the Claude
//! usage limits, which follow the workspace.

use rlab_core::agent::{LimitStatus, Usage};
use rlab_core::project::{layout, settings};
use rlab_core::runs::targets;
use serde::Serialize;
use tauri::State;

use super::agent::{AgentChoices, AgentForm, agent_choices};
use super::checker::{CheckerView, checker_view};
use super::files::{SettingsFile, settings_file};
use super::mcp::{McpView, mcp_view};
use super::skills::{SkillsView, skills_view};
use super::{Places, prefs};
use crate::commands::status::facts::workspace_claude_usage;
use crate::engine::Engine;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub root: String,
    /// The name Assay shows; the folder's own name when none is set.
    pub name: String,
    pub folder_name: String,
    pub config: SettingsFile,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    pub form: AgentForm,
    /// Why saving is refused: the agent settings could not be read, and saving defaults
    /// over them would wipe them.
    pub locked: Option<String>,
    pub choices: AgentChoices,
    pub prefs_path: Option<String>,
    /// Why saving is refused: the personal settings file could not be read.
    pub personal_problem: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TargetsView {
    /// `None` without a project.
    pub project: Option<SettingsFile>,
    /// `None` without HOME or XDG_CONFIG_HOME.
    pub personal: Option<SettingsFile>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    /// `None` when the open folder is not a research project.
    pub project: Option<ProjectView>,
    pub agent: AgentView,
    pub checker: Option<CheckerView>,
    /// `None` when the open folder is not a research project.
    pub skills: Option<SkillsView>,
    pub mcp: McpView,
    pub targets: TargetsView,
    /// Files that could not be read, in the researcher's words.
    pub problems: Vec<String>,
}

fn project_view(root: &std::path::Path, problems: &mut Vec<String>) -> Option<ProjectView> {
    let folder_name = rlab_app::projects::folder_name(root);
    let name = match settings::project_name(root) {
        Ok(name) => name.unwrap_or_else(|| folder_name.clone()),
        Err(error) => {
            problems.push(error.to_string());
            folder_name.clone()
        }
    };
    let config = settings_file(&layout::config_path(root))
        .map_err(|error| problems.push(error))
        .ok()?;
    Some(ProjectView {
        root: root.display().to_string(),
        name,
        folder_name,
        config,
    })
}

fn agent_view(places: &Places, problems: &mut Vec<String>) -> AgentView {
    let (personal, personal_problem) = match prefs::read(places) {
        Ok(personal) => (personal, None),
        Err(error) => {
            problems.push(error.clone());
            (settings::AgentPrefs::default(), Some(error))
        }
    };
    let (shared, locked) = match places.project.as_deref().map(settings::load) {
        Some(Err(error)) => {
            let error = format!("Cannot read the agent settings: {error}");
            problems.push(error.clone());
            (settings::AgentSettings::default(), Some(error))
        }
        Some(Ok(shared)) => (shared, None),
        None => (settings::AgentSettings::default(), None),
    };
    AgentView {
        form: AgentForm::from_settings(&shared, &personal),
        locked,
        choices: agent_choices(),
        prefs_path: places.prefs.as_ref().map(|path| path.display().to_string()),
        personal_problem,
    }
}

fn targets_view(places: &Places, problems: &mut Vec<String>) -> TargetsView {
    let mut read = |path: std::path::PathBuf| {
        settings_file(&path)
            .map_err(|error| problems.push(error))
            .ok()
    };
    TargetsView {
        project: places
            .project
            .as_deref()
            .map(targets::project_targets_path)
            .and_then(&mut read),
        personal: places.personal_targets.clone().and_then(&mut read),
    }
}

pub fn settings_view(places: &Places) -> SettingsView {
    let mut problems = Vec::new();
    let project = places
        .project
        .as_deref()
        .and_then(|root| project_view(root, &mut problems));
    let agent = agent_view(places, &mut problems);
    let mcp = mcp_view(places, &mut Vec::new());
    let checker = places.project.as_deref().map(checker_view);
    let skills = places
        .project
        .as_deref()
        .map(|root| skills_view(root, &places.skill_homes));
    let targets = targets_view(places, &mut problems);
    SettingsView {
        project,
        agent,
        checker,
        skills,
        mcp,
        targets,
        problems,
    }
}

/// Everything the dialog edits, as it is on disk now.
#[tauri::command]
#[specta::specta]
pub async fn settings_load(engine: State<'_, Engine>) -> Result<SettingsView, String> {
    let places = super::places(&engine).await?;
    super::blocking(move || Ok(settings_view(&places))).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum LimitState {
    Allowed,
    Warning,
    Rejected,
}

impl From<LimitStatus> for LimitState {
    fn from(status: LimitStatus) -> Self {
        match status {
            LimitStatus::Allowed => LimitState::Allowed,
            LimitStatus::Warning => LimitState::Warning,
            LimitStatus::Rejected => LimitState::Rejected,
        }
    }
}

/// Claude plan usage as the latest session reported it. Fractions are 0 to 1.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeUsage {
    pub state: LimitState,
    pub five_hour: Option<f64>,
    pub seven_day: Option<f64>,
    /// Unix seconds; `None` when not reported.
    pub resets_at: Option<f64>,
}

impl From<Usage> for ClaudeUsage {
    fn from(usage: Usage) -> Self {
        let clamp = |fraction: f64| fraction.clamp(0.0, 1.0);
        ClaudeUsage {
            state: usage.status.into(),
            five_hour: usage.five_hour.map(clamp),
            seven_day: usage.seven_day.map(clamp),
            resets_at: (usage.resets_at > 0).then_some(usage.resets_at as f64),
        }
    }
}

/// The usage limits any running Claude session has reported, if one has.
#[tauri::command]
#[specta::specta]
pub async fn settings_usage(engine: State<'_, Engine>) -> Result<Option<ClaudeUsage>, String> {
    engine
        .read(|workspace| workspace_claude_usage(workspace).map(ClaudeUsage::from))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::checker::ChecksState;
    use crate::commands::settings::testing::Fixture;

    #[test]
    fn a_project_shows_every_tab_from_its_files() {
        let fixture = Fixture::new(
            "[project]\nname = \"Grid cells\"\n\n[agents]\nmodel = \"opus\"\nmax_sessions = 3\n",
        );
        let view = settings_view(&fixture.places);
        let project = view.project.unwrap();
        assert_eq!(project.name, "Grid cells");
        assert_eq!(project.folder_name, "project");
        assert!(project.config.text.contains("Grid cells"));
        assert_eq!(view.agent.form.model, "opus");
        assert_eq!(view.agent.form.max_sessions, 3);
        assert_eq!(view.agent.locked, None);
        assert_eq!(view.checker.unwrap().checks, ChecksState::On);
        assert!(!view.targets.project.unwrap().exists);
        assert!(view.targets.personal.is_some());
        assert!(view.problems.is_empty());
    }

    #[test]
    fn an_unreadable_config_locks_the_agent_tab_and_says_why() {
        let fixture = Fixture::new("[agents\n");
        let view = settings_view(&fixture.places);
        assert!(
            view.agent
                .locked
                .unwrap()
                .starts_with("Cannot read the agent settings")
        );
        assert!(!view.problems.is_empty());
        assert_eq!(view.project.unwrap().config.text, "[agents\n");
    }

    #[test]
    fn without_a_project_only_personal_settings_are_shown() {
        let mut fixture = Fixture::new("");
        fixture.places.project = None;
        let view = settings_view(&fixture.places);
        assert!(view.project.is_none());
        assert!(view.checker.is_none());
        assert!(view.targets.project.is_none());
        assert!(view.targets.personal.is_some());
        assert_eq!(view.agent.locked, None);
    }

    #[test]
    fn usage_fractions_are_clamped_and_a_zero_reset_is_unknown() {
        let usage = ClaudeUsage::from(Usage {
            status: LimitStatus::Warning,
            resets_at: 0,
            five_hour: Some(1.4),
            seven_day: None,
        });
        assert_eq!(usage.state, LimitState::Warning);
        assert_eq!(usage.five_hour, Some(1.0));
        assert_eq!(usage.resets_at, None);
    }
}
