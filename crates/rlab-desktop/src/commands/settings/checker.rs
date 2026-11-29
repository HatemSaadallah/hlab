//! The Core checker tab: turning independent checks on or off, and the first selected
//! checker's program and model.

use std::path::Path;

use rlab_core::checker::config::{DEFAULT_CHECKER, ProjectChecks, save_primary_checker};
use rlab_core::types::CheckerBackend;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::{CheckerProgram, SettingsChoice, choices};
use crate::engine::Engine;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ChecksState {
    On,
    Off,
    /// The checker settings cannot be read; the switch is disabled.
    Unreadable,
}

/// What the checker form edits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckerForm {
    pub program: CheckerProgram,
    /// Blank uses the program's default.
    pub model: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckerView {
    pub checks: ChecksState,
    /// Whether a full run needs the checker's review of its plan first.
    pub plan_review: bool,
    /// The checker that the form edits: the first one the project selects.
    pub name: String,
    pub form: CheckerForm,
    pub programs: Vec<SettingsChoice<CheckerProgram>>,
    /// Why the settings could not be read, in the researcher's words.
    pub problem: Option<String>,
}

pub fn checker_view(root: &Path) -> CheckerView {
    let mut view = CheckerView {
        checks: ChecksState::On,
        plan_review: false,
        name: DEFAULT_CHECKER.into(),
        form: CheckerForm {
            program: CheckerBackend::default().into(),
            model: String::new(),
        },
        programs: choices::checker_programs(),
        problem: None,
    };
    let checks = match ProjectChecks::load(root) {
        Ok(checks) => checks,
        Err(error) => {
            view.checks = ChecksState::Unreadable;
            view.problem = Some(format!("Cannot read the checker settings: {error}"));
            return view;
        }
    };
    view.plan_review = checks.check.plan_review;
    view.checks = if checks.check.enabled {
        ChecksState::On
    } else {
        ChecksState::Off
    };
    match checks.selected() {
        Ok(selected) => {
            if let Some((name, config)) = selected.into_iter().next() {
                view.name = name;
                view.form.program = config.backend.into();
                view.form.model = config.model.unwrap_or_default();
            }
        }
        Err(error) => view.problem = Some(error.to_string()),
    }
    view
}

pub fn set_checks_enabled(root: &Path, enabled: bool) -> Result<String, String> {
    rlab_core::project::settings::save_checks_enabled(root, enabled)
        .map_err(|err| err.to_string())?;
    Ok(if enabled {
        "Independent checks are on. Each substep is checked before it counts as done.".into()
    } else {
        "Independent checks are off. Substeps count as done without a check.".into()
    })
}

pub fn set_plan_review(root: &Path, on: bool) -> Result<String, String> {
    rlab_core::project::settings::save_plan_review(root, on).map_err(|err| err.to_string())?;
    Ok(if on {
        "Plans are reviewed before full runs. A failed review holds the run until the plan is fixed.".into()
    } else {
        "Full runs start without a plan review.".into()
    })
}

/// Save the form into the checker the project selects first; a file Assay cannot parse is
/// refused and left as it is.
pub fn save_checker(root: &Path, form: &CheckerForm) -> Result<String, String> {
    let view = checker_view(root);
    if view.checks == ChecksState::Unreadable {
        return Err(view.problem.unwrap_or_default());
    }
    let model = form.model.trim();
    let model = (!model.is_empty()).then_some(model);
    save_primary_checker(root, &view.name, form.program.into(), model)
        .map_err(|err| err.to_string())?;
    Ok(format!(
        "Saved {} as the core checker.",
        form.program.label()
    ))
}

#[tauri::command]
#[specta::specta]
pub async fn settings_set_checks_enabled(
    engine: State<'_, Engine>,
    enabled: bool,
) -> Result<String, String> {
    let places = super::places(&engine).await?;
    let message = super::blocking(move || {
        let root = places.require_project()?;
        set_checks_enabled(root, enabled)
    })
    .await?;
    super::announce(&engine).await?;
    Ok(message)
}

#[tauri::command]
#[specta::specta]
pub async fn settings_set_plan_review(
    engine: State<'_, Engine>,
    on: bool,
) -> Result<String, String> {
    let places = super::places(&engine).await?;
    let message = super::blocking(move || set_plan_review(places.require_project()?, on)).await?;
    super::announce(&engine).await?;
    Ok(message)
}

/// Saving announces a change, so the footer shows the new checker at once.
#[tauri::command]
#[specta::specta]
pub async fn settings_save_checker(
    engine: State<'_, Engine>,
    form: CheckerForm,
) -> Result<String, String> {
    let places = super::places(&engine).await?;
    let message = super::blocking(move || save_checker(places.require_project()?, &form)).await?;
    super::announce(&engine).await?;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::testing::Fixture;

    #[test]
    fn an_empty_config_uses_the_default_checker_and_checks_are_on() {
        let fixture = Fixture::new("");
        let view = checker_view(fixture.root());
        assert_eq!(view.checks, ChecksState::On);
        assert_eq!(view.name, DEFAULT_CHECKER);
        assert_eq!(view.form.program, CheckerProgram::Codex);
        assert_eq!(view.problem, None);
    }

    #[test]
    fn the_first_selected_checker_is_edited() {
        let fixture = Fixture::new(
            "[check]\nenabled = false\ncheckers = [\"second\", \"first\"]\n\n[checkers.first]\nbackend = \"codex\"\n\n[checkers.second]\nbackend = \"claude\"\nmodel = \"opus\"\n",
        );
        let view = checker_view(fixture.root());
        assert_eq!(view.checks, ChecksState::Off);
        assert_eq!(view.name, "second");
        assert_eq!(view.form.program, CheckerProgram::Claude);
        assert_eq!(view.form.model, "opus");
        let form = CheckerForm {
            program: CheckerProgram::Agy,
            model: " ".into(),
        };
        assert_eq!(
            save_checker(fixture.root(), &form).unwrap(),
            "Saved AGY CLI as the core checker."
        );
        let view = checker_view(fixture.root());
        assert_eq!(view.form.program, CheckerProgram::Agy);
        assert_eq!(view.form.model, "");
        assert!(
            fixture
                .config()
                .contains("[checkers.first]\nbackend = \"codex\"")
        );
    }

    #[test]
    fn a_broken_config_is_unreadable_and_not_saved_over() {
        let fixture = Fixture::new("[check\n");
        let view = checker_view(fixture.root());
        assert_eq!(view.checks, ChecksState::Unreadable);
        assert!(
            view.problem
                .unwrap()
                .starts_with("Cannot read the checker settings")
        );
        let form = CheckerForm {
            program: CheckerProgram::Claude,
            model: String::new(),
        };
        assert!(save_checker(fixture.root(), &form).is_err());
        assert_eq!(fixture.config(), "[check\n");
    }

    #[test]
    fn turning_checks_off_and_on_is_saved() {
        let fixture = Fixture::new("");
        assert!(
            set_checks_enabled(fixture.root(), false)
                .unwrap()
                .contains("off")
        );
        assert_eq!(checker_view(fixture.root()).checks, ChecksState::Off);
        set_checks_enabled(fixture.root(), true).unwrap();
        assert_eq!(checker_view(fixture.root()).checks, ChecksState::On);
    }

    #[test]
    fn a_selected_checker_without_a_table_is_a_problem() {
        let fixture = Fixture::new("[check]\ncheckers = [\"ghost\"]\n");
        let view = checker_view(fixture.root());
        assert!(view.problem.unwrap().contains("ghost"));
    }
}
