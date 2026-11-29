//! The Project and Compute targets tabs: whole files edited as text (`.rlab/rlab.toml`,
//! `research/targets.toml`, `~/.config/rlab/targets.toml`) and the project's display name.
//! Text is only written when it parses, so a typo never replaces a working file.

use std::path::Path;

use rlab_core::checker::config::ProjectChecks;
use rlab_core::project::settings::{AgentSettings, GitSettings};
use rlab_core::project::{layout, settings};
use rlab_core::runs::targets;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::Places;
use crate::engine::Engine;

/// Where a parse failed, for showing next to the editor.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TomlProblem {
    pub message: String,
    /// 1-based line of the mistake, when the parser knows it.
    pub line: Option<u32>,
}

/// One editable file: where it is and what it holds now (empty when it does not exist).
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SettingsFile {
    pub path: String,
    pub text: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum TargetsScope {
    Project,
    Personal,
}

pub fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("Could not read {}: {err}", path.display())),
    }
}

pub fn settings_file(path: &Path) -> Result<SettingsFile, String> {
    let text = read_optional(path)?;
    Ok(SettingsFile {
        path: path.display().to_string(),
        exists: text.is_some(),
        text: text.unwrap_or_default(),
    })
}

fn line_of(text: &str, offset: usize) -> u32 {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    u32::try_from(line).unwrap_or(u32::MAX)
}

/// Whether `text` is TOML, and if not, the parser's message and line.
pub fn check_toml(text: &str) -> Option<TomlProblem> {
    let error = text.parse::<toml::Table>().err()?;
    Some(TomlProblem {
        message: error.message().trim().to_string(),
        line: error.span().map(|span| line_of(text, span.start)),
    })
}

/// A targets file must be TOML and hold targets Assay can use.
pub fn check_targets(text: &str) -> Option<TomlProblem> {
    if let Some(problem) = check_toml(text) {
        return Some(problem);
    }
    let error = targets::parse_file(text).err()?;
    Some(TomlProblem {
        message: error.to_string(),
        line: None,
    })
}

/// The project config must be TOML that every reader of it accepts: the agent and git
/// settings, the checkers, and the project's name. A value such as `runs_on = "claud"`
/// would otherwise save fine and then lock the Agent tab and the footer.
pub fn check_project_config(text: &str) -> Option<TomlProblem> {
    if let Some(problem) = check_toml(text) {
        return Some(problem);
    }
    let message = project_config_error(text)?;
    Some(TomlProblem {
        message,
        line: None,
    })
}

fn project_config_error(text: &str) -> Option<String> {
    let table: toml::Table = text.parse().ok()?;
    if let Some(agents) = table.get("agents")
        && let Err(err) = agents.clone().try_into::<AgentSettings>()
    {
        return Some(format!("[agents]: {}", err.message().trim()));
    }
    if let Some(git) = table.get("git")
        && let Err(err) = git.clone().try_into::<GitSettings>()
    {
        return Some(format!("[git]: {}", err.message().trim()));
    }
    if let Err(err) = toml::from_str::<ProjectChecks>(text) {
        return Some(format!("[check] or [checkers]: {}", err.message().trim()));
    }
    let name = table.get("project").map(|project| project.get("name"));
    match name {
        Some(None) if !table["project"].is_table() => Some("[project] must be a table".into()),
        Some(Some(name)) if !name.is_str() => Some("[project] name must be text".into()),
        _ => None,
    }
}

/// Write `text` to `path` if it is valid TOML, creating the folder.
pub fn save_toml(path: &Path, text: &str) -> Result<(), String> {
    if let Some(problem) = check_toml(text) {
        let at = problem
            .line
            .map(|line| format!(" (line {line})"))
            .unwrap_or_default();
        return Err(format!("Not saved: invalid TOML{at}: {}", problem.message));
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("Could not determine parent folder for {}.", path.display()))?;
    std::fs::create_dir_all(parent)
        .map_err(|err| format!("Could not create {}: {err}", parent.display()))?;
    rlab_core::util::fs::write_atomic(path, text)
        .map_err(|err| format!("Could not save {}: {err}", path.display()))
}

pub fn check_project_name(name: &str) -> Option<String> {
    settings::with_project_name("", name).err()
}

/// Set the name in the config on disk, keeping the rest of the file as it is.
pub fn save_project_name(root: &Path, name: &str) -> Result<String, String> {
    let path = layout::config_path(root);
    let source = read_optional(&path)?.unwrap_or_default();
    let updated = settings::with_project_name(&source, name)?;
    save_toml(&path, &updated)?;
    Ok("Saved the project name. The folder keeps its name.".into())
}

pub fn save_project_config(root: &Path, text: &str) -> Result<String, String> {
    if let Some(problem) = project_config_error(text) {
        return Err(format!("Not saved: {problem}"));
    }
    save_toml(&layout::config_path(root), text)?;
    Ok("Saved the project config. The other tabs now show what it says.".into())
}

pub fn targets_path(places: &Places, scope: TargetsScope) -> Result<std::path::PathBuf, String> {
    match scope {
        TargetsScope::Project => Ok(targets::project_targets_path(places.require_project()?)),
        TargetsScope::Personal => places
            .personal_targets
            .clone()
            .ok_or_else(|| "Personal targets require HOME or XDG_CONFIG_HOME.".to_string()),
    }
}

pub fn save_targets(places: &Places, scope: TargetsScope, text: &str) -> Result<String, String> {
    if let Some(problem) = check_targets(text) {
        return Err(format!("Not saved: {}", problem.message));
    }
    save_toml(&targets_path(places, scope)?, text)?;
    Ok(match scope {
        TargetsScope::Project => "Saved the project's compute targets.".into(),
        TargetsScope::Personal => "Saved your personal compute targets.".into(),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn settings_check_project_config(text: String) -> Result<Option<TomlProblem>, String> {
    Ok(check_project_config(&text))
}

#[tauri::command]
#[specta::specta]
pub async fn settings_check_targets(text: String) -> Result<Option<TomlProblem>, String> {
    Ok(check_targets(&text))
}

#[tauri::command]
#[specta::specta]
pub async fn settings_check_project_name(name: String) -> Result<Option<String>, String> {
    Ok(check_project_name(&name))
}

#[tauri::command]
#[specta::specta]
pub async fn settings_save_project_name(
    engine: State<'_, Engine>,
    name: String,
) -> Result<String, String> {
    let places = super::places(&engine).await?;
    let message =
        super::blocking(move || save_project_name(places.require_project()?, &name)).await?;
    super::announce(&engine).await?;
    Ok(message)
}

#[tauri::command]
#[specta::specta]
pub async fn settings_save_project_config(
    engine: State<'_, Engine>,
    text: String,
) -> Result<String, String> {
    let places = super::places(&engine).await?;
    let message =
        super::blocking(move || save_project_config(places.require_project()?, &text)).await?;
    super::announce(&engine).await?;
    Ok(message)
}

/// Saving announces a change, so the Compute tab reads the targets again.
#[tauri::command]
#[specta::specta]
pub async fn settings_save_targets(
    engine: State<'_, Engine>,
    scope: TargetsScope,
    text: String,
) -> Result<String, String> {
    let places = super::places(&engine).await?;
    let message = super::blocking(move || save_targets(&places, scope, &text)).await?;
    super::announce(&engine).await?;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::testing::Fixture;

    #[test]
    fn invalid_toml_names_the_line_and_is_not_written() {
        let fixture = Fixture::new("[agents]\n");
        let problem = check_toml("[agents]\nmodel = \nx = 1\n").unwrap();
        assert_eq!(problem.line, Some(2));
        let error = save_project_config(fixture.root(), "[agents]\nmodel = \n").unwrap_err();
        assert!(error.starts_with("Not saved: invalid TOML (line 2)"));
        assert_eq!(fixture.config(), "[agents]\n");
        assert_eq!(check_toml("[ok]\n"), None);
    }

    #[test]
    fn a_config_the_other_tabs_cannot_read_is_not_written() {
        let fixture = Fixture::new("[agents]\n");
        let unknown = "[agents]\nruns_on = \"claud\"\n";
        assert!(
            check_project_config(unknown)
                .unwrap()
                .message
                .starts_with("[agents]")
        );
        let error = save_project_config(fixture.root(), unknown).unwrap_err();
        assert!(error.starts_with("Not saved: [agents]"), "{error}");
        let wrong_type = "[agents]\nmax_sessions = \"3\"\n";
        assert!(save_project_config(fixture.root(), wrong_type).is_err());
        assert!(save_project_config(fixture.root(), "[check]\nenabled = \"yes\"\n").is_err());
        assert!(save_project_config(fixture.root(), "[git]\nauto_push = 1\n").is_err());
        assert!(save_project_config(fixture.root(), "project = 3\n").is_err());
        assert!(save_project_config(fixture.root(), "[project]\nname = 3\n").is_err());
        assert_eq!(fixture.config(), "[agents]\n");
        let fine = "[project]\nname = \"Grid\"\n[agents]\nruns_on = \"codex\"\nmax_sessions = 3\n";
        assert_eq!(check_project_config(fine), None);
        save_project_config(fixture.root(), fine).unwrap();
        assert_eq!(settings::load(fixture.root()).unwrap().max_sessions, 3);
    }

    #[test]
    fn the_project_name_is_set_without_touching_the_rest() {
        let fixture = Fixture::new("# notes\n[agents]\nmodel = \"opus\"\n");
        save_project_name(fixture.root(), "  Grid cells  ").unwrap();
        let text = fixture.config();
        assert!(text.contains("# notes"));
        assert!(text.contains("model = \"opus\""));
        assert_eq!(
            settings::project_name(fixture.root()).unwrap().as_deref(),
            Some("Grid cells")
        );
        assert!(check_project_name(" ").is_some());
        assert!(save_project_name(fixture.root(), "").is_err());
    }

    #[test]
    fn a_missing_file_reads_as_empty() {
        let fixture = Fixture::new("");
        let file = settings_file(&fixture.dir.path().join("missing.toml")).unwrap();
        assert!(!file.exists);
        assert_eq!(file.text, "");
    }

    #[test]
    fn targets_are_saved_to_their_scope_and_creates_the_folder() {
        let fixture = Fixture::new("");
        let text = "[targets.hpc]\nkind = \"slurm\"\nhost = \"login\"\n";
        save_targets(&fixture.places, TargetsScope::Project, text).unwrap();
        let project = fixture.root().join("research/targets.toml");
        assert_eq!(std::fs::read_to_string(project).unwrap(), text);
        save_targets(&fixture.places, TargetsScope::Personal, text).unwrap();
        let personal = fixture.places.personal_targets.clone().unwrap();
        assert_eq!(std::fs::read_to_string(personal).unwrap(), text);
    }

    #[test]
    fn targets_rlab_cannot_use_are_refused() {
        let fixture = Fixture::new("");
        let text = "[targets.hpc]\nkind = \"slurm\"\nhost = \"a\\nb\"\n";
        assert!(check_targets(text).is_some());
        assert!(save_targets(&fixture.places, TargetsScope::Project, text).is_err());
        assert!(!fixture.root().join("research/targets.toml").exists());
    }

    #[test]
    fn personal_targets_need_a_home() {
        let mut fixture = Fixture::new("");
        fixture.places.personal_targets = None;
        let error = save_targets(&fixture.places, TargetsScope::Personal, "").unwrap_err();
        assert!(error.contains("HOME"));
    }
}
