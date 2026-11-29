//! What the footer says about the independent checker. Worked out when the settings are
//! read (it reads Codex's own config file), never per frame.

use std::path::{Path, PathBuf};

use rlab_core::checker::config::{
    CheckerConfig, DEFAULT_CHECKER, EffectiveModel, ModelSource, ProjectChecks, backend_label,
    effective_model,
};
use rlab_core::types::CheckerBackend;

/// The project's first checker as the footer and its popover show it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckerSummary {
    /// The `[checkers.<name>]` table it comes from.
    pub name: String,
    pub backend: Option<CheckerBackend>,
    /// The model the project sets, if any (not the backend's default).
    pub project_model: Option<String>,
    /// `None` when the settings could not be read.
    pub enabled: Option<bool>,
    /// Short, for the chip: "Codex · gpt-6.1-sol", "Off".
    pub label: String,
    /// The rest: "Codex's own default · reasoning high · ChatGPT sign-in".
    pub detail: Option<String>,
    /// Shown when the model cannot be trusted to work.
    pub warning: Option<String>,
}

impl CheckerSummary {
    pub fn read(checks: Option<&ProjectChecks>) -> CheckerSummary {
        let Some(checks) = checks else {
            return CheckerSummary {
                name: DEFAULT_CHECKER.to_string(),
                label: "Unreadable".to_string(),
                detail: Some("the project settings could not be read".to_string()),
                ..CheckerSummary::default()
            };
        };
        let name = checks
            .check
            .checkers
            .first()
            .cloned()
            .unwrap_or_else(|| DEFAULT_CHECKER.to_string());
        let enabled = Some(checks.check.enabled);
        let Some(checker) = checks.checkers.get(&name) else {
            let detail = format!("the project names “{name}” but does not set it up");
            return CheckerSummary {
                name,
                enabled,
                label: "Not set up".to_string(),
                detail: Some(detail),
                ..CheckerSummary::default()
            };
        };
        let summary = describe(&name, checker, &effective_model(checker));
        if checks.check.enabled {
            CheckerSummary { enabled, ..summary }
        } else {
            // Off keeps the backend and model so the popover still shows what turning it
            // back on would use.
            CheckerSummary {
                enabled,
                label: "Off".to_string(),
                detail: Some("substeps are not checked independently".to_string()),
                warning: None,
                ..summary
            }
        }
    }
}

/// The summary of one configured checker, given the model it would run.
fn describe(name: &str, checker: &CheckerConfig, effective: &EffectiveModel) -> CheckerSummary {
    let backend = checker.backend;
    let label = match backend {
        CheckerBackend::Command => "Custom command".to_string(),
        CheckerBackend::Codex | CheckerBackend::Claude | CheckerBackend::Agy => {
            let model = effective.model.as_deref().unwrap_or("default model");
            format!("{} · {model}", backend_label(backend))
        }
    };
    let mut details = Vec::new();
    if matches!(effective.source, ModelSource::BackendDefault(_)) {
        details.push(format!("{}'s own default", backend_label(backend)));
    }
    if let Some(effort) = &effective.effort {
        details.push(format!("reasoning {effort}"));
    }
    match backend {
        CheckerBackend::Codex => details.push("ChatGPT sign-in".to_string()),
        CheckerBackend::Agy => details.push("Antigravity sign-in".to_string()),
        CheckerBackend::Claude | CheckerBackend::Command => {}
    }
    CheckerSummary {
        name: name.to_string(),
        backend: Some(backend),
        project_model: checker.model.clone(),
        enabled: Some(true),
        label,
        detail: (!details.is_empty()).then(|| details.join(" · ")),
        warning: unverified_default(backend, &effective.source),
    }
}

/// A Codex model taken from `~/.codex/config.toml` may be one the researcher's ChatGPT
/// sign-in refuses; Assay only finds out when a check runs.
fn unverified_default(backend: CheckerBackend, source: &ModelSource) -> Option<String> {
    let ModelSource::BackendDefault(path) = source else {
        return None;
    };
    if backend != CheckerBackend::Codex {
        return None;
    }
    Some(format!(
        "This model is Codex's own default, from {}. Assay cannot tell whether your ChatGPT \
         sign-in accepts it; if checks fail with “model not found”, choose a model here.",
        home_relative(path)
    ))
}

fn home_relative(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// The model a checker keeps when its backend changes: only within the same backend,
/// because another backend's model id would not exist there.
pub fn model_after_backend_change(
    current: Option<CheckerBackend>,
    model: Option<&str>,
    target: CheckerBackend,
) -> Option<String> {
    model
        .filter(|_| current == Some(target))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks_from(text: &str) -> ProjectChecks {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        std::fs::write(dir.path().join(".rlab/rlab.toml"), text).unwrap();
        ProjectChecks::load(dir.path()).unwrap()
    }

    #[test]
    fn a_project_model_is_shown_as_chosen() {
        let checks = checks_from("[checkers.codex]\nbackend = \"claude\"\nmodel = \"opus\"\n");
        let summary = CheckerSummary::read(Some(&checks));
        assert_eq!(summary.label, "Claude · opus");
        assert_eq!(summary.detail, None);
        assert_eq!(summary.project_model.as_deref(), Some("opus"));
        assert_eq!(summary.enabled, Some(true));
        assert_eq!(summary.warning, None);
    }

    #[test]
    fn turned_off_checks_say_so_but_keep_the_backend() {
        let checks = checks_from(
            "[check]\nenabled = false\n[checkers.codex]\nbackend = \"agy\"\nmodel = \"g\"\n",
        );
        let summary = CheckerSummary::read(Some(&checks));
        assert_eq!(summary.label, "Off");
        assert_eq!(summary.enabled, Some(false));
        assert_eq!(summary.backend, Some(CheckerBackend::Agy));
    }

    #[test]
    fn a_named_checker_without_a_table_is_not_set_up() {
        let checks = checks_from("[check]\ncheckers = [\"strict\"]\n");
        let summary = CheckerSummary::read(Some(&checks));
        assert_eq!(summary.label, "Not set up");
        assert!(summary.detail.unwrap().contains("“strict”"));
        assert_eq!(summary.backend, None);
    }

    #[test]
    fn unreadable_settings_are_said_plainly() {
        let summary = CheckerSummary::read(None);
        assert_eq!(summary.label, "Unreadable");
        assert_eq!(summary.enabled, None);
    }

    #[test]
    fn codex_defaults_from_its_config_carry_a_warning() {
        let checker = CheckerConfig::default();
        let effective = EffectiveModel {
            model: Some("gpt-6.1-sol".into()),
            effort: Some("high".into()),
            source: ModelSource::BackendDefault(PathBuf::from("/x/.codex/config.toml")),
        };
        let summary = describe("codex", &checker, &effective);
        assert_eq!(summary.label, "Codex · gpt-6.1-sol");
        assert_eq!(
            summary.detail.as_deref(),
            Some("Codex's own default · reasoning high · ChatGPT sign-in")
        );
        assert!(summary.warning.unwrap().contains("/x/.codex/config.toml"));
    }

    #[test]
    fn a_model_carries_over_only_within_the_same_backend() {
        let codex = Some(CheckerBackend::Codex);
        let kept = model_after_backend_change(codex, Some("o9"), CheckerBackend::Codex);
        assert_eq!(kept.as_deref(), Some("o9"));
        let moved = model_after_backend_change(codex, Some("o9"), CheckerBackend::Claude);
        assert_eq!(moved, None);
    }
}
