//! What the footer says about the independent checker, worked out when the settings are
//! read (it reads `~/.codex/config.toml`), so drawing never touches the disk.

use std::path::Path;

use rlab_core::checker::config::{
    DEFAULT_CHECKER, ModelSource, ProjectChecks, backend_label, effective_model,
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
    pub label: String,
    /// Shown in the popover when the model cannot be trusted to work.
    pub warning: Option<String>,
}

impl CheckerSummary {
    pub fn read(checks: Option<&ProjectChecks>) -> CheckerSummary {
        let Some(checks) = checks else {
            return CheckerSummary {
                name: DEFAULT_CHECKER.to_string(),
                label: "unreadable checker settings".to_string(),
                ..CheckerSummary::default()
            };
        };
        let name = checks
            .check
            .checkers
            .first()
            .cloned()
            .unwrap_or_else(|| DEFAULT_CHECKER.to_string());
        if !checks.check.enabled {
            return CheckerSummary {
                name,
                label: "Off (skipped)".to_string(),
                ..CheckerSummary::default()
            };
        }
        let Some(checker) = checks.checkers.get(&name) else {
            let label = format!("{name} (not configured)");
            return CheckerSummary {
                name,
                label,
                ..CheckerSummary::default()
            };
        };
        let effective = effective_model(checker);
        let model = model_label(effective.model.as_deref(), &effective.source);
        let mut label = format!("{} · {model}", backend_label(checker.backend));
        if let Some(effort) = &effective.effort {
            label.push_str(&format!(" · reasoning {effort}"));
        }
        match checker.backend {
            CheckerBackend::Codex => label.push_str(" · ChatGPT sign-in"),
            CheckerBackend::Agy => label.push_str(" · Antigravity"),
            CheckerBackend::Claude | CheckerBackend::Command => {}
        }
        CheckerSummary {
            name,
            backend: Some(checker.backend),
            project_model: checker.model.clone(),
            label,
            warning: unverified_default(checker.backend, &effective.source),
        }
    }
}

fn model_label(model: Option<&str>, source: &ModelSource) -> String {
    match (model, source) {
        (Some(model), ModelSource::BackendDefault(_)) => format!("{model} (backend default)"),
        (Some(model), _) => model.to_string(),
        (None, _) => "default model".to_string(),
    }
}

/// A Codex model taken from `~/.codex/config.toml` may be one the researcher's ChatGPT
/// sign-in refuses; rlab only finds out when a check runs.
fn unverified_default(backend: CheckerBackend, source: &ModelSource) -> Option<String> {
    let ModelSource::BackendDefault(path) = source else {
        return None;
    };
    if backend != CheckerBackend::Codex {
        return None;
    }
    Some(format!(
        "This model is Codex's own default, from {}. rlab cannot tell whether your ChatGPT \
         sign-in accepts it; if checks fail with “model not found”, choose a model here.",
        home_relative(path)
    ))
}

fn home_relative(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}
