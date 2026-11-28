//! The models each backend offers as one-click presets. A blank id means the backend's
//! own default; anything else the researcher types is passed through as a model id.

use rlab_core::types::{AgentBackend, Model};
use serde::Serialize;

/// Codex models offered as presets, as (id, label).
const CODEX_MODELS: [(&str, &str); 2] = [("", "Account default"), ("gpt-6.1-sol", "gpt-6.1-sol")];

/// AGY models offered as presets, as (id, label).
const AGY_MODELS: [(&str, &str); 5] = [
    ("", "Default"),
    ("gemini-4-neon-high", "Gemini 4 Neon"),
    ("gemini-4-carbon-high", "Gemini 4 Carbon"),
    ("gemini-3.8-flash-high", "Gemini 3.8 Flash"),
    ("claude-opus-5-5-high", "Claude Opus 5.5"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModelPreset {
    /// Blank for the backend's default.
    pub id: String,
    pub label: String,
}

/// A model picker: the presets, and the model now chosen (blank for the default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModelPicker {
    pub presets: Vec<ModelPreset>,
    pub current: String,
    /// Whether `current` is one of the presets; when not, the custom field shows it.
    pub current_is_preset: bool,
}

impl ModelPicker {
    pub fn new(presets: Vec<ModelPreset>, current: String) -> ModelPicker {
        let current_is_preset = presets.iter().any(|preset| preset.id == current);
        ModelPicker {
            presets,
            current,
            current_is_preset,
        }
    }
}

fn preset(id: &str, label: &str) -> ModelPreset {
    ModelPreset {
        id: id.to_string(),
        label: label.to_string(),
    }
}

/// The preset models offered for `backend`. Claude's default is stored as `default`,
/// the others' as blank, matching what the settings file keeps.
pub fn model_presets(backend: AgentBackend) -> Vec<ModelPreset> {
    match backend {
        AgentBackend::Claude => Model::CHOICES
            .iter()
            .map(|model| preset(model.as_str(), model.label()))
            .collect(),
        AgentBackend::Codex => CODEX_MODELS
            .iter()
            .map(|(id, label)| preset(id, label))
            .collect(),
        AgentBackend::Agy => AGY_MODELS
            .iter()
            .map(|(id, label)| preset(id, label))
            .collect(),
    }
}

/// The lead's presets: "Same as work" (blank, so the lead follows the work model) and
/// the backend's named models. The backend's own blank default is left out, because
/// blank already means "same as work" here.
pub fn lead_presets(backend: AgentBackend) -> Vec<ModelPreset> {
    let mut presets = vec![preset("", "Same as work")];
    presets.extend(
        model_presets(backend)
            .into_iter()
            .filter(|preset| !preset.id.is_empty() && preset.id != Model::Default.as_str()),
    );
    presets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_backend_offers_its_default_first() {
        assert_eq!(model_presets(AgentBackend::Claude)[0].id, "default");
        assert_eq!(
            model_presets(AgentBackend::Codex)[0].label,
            "Account default"
        );
        assert_eq!(model_presets(AgentBackend::Agy)[0].id, "");
        assert_eq!(model_presets(AgentBackend::Agy).len(), 5);
    }

    #[test]
    fn the_lead_offers_same_as_work_instead_of_the_backend_default() {
        for backend in AgentBackend::ALL {
            let presets = lead_presets(backend);
            assert_eq!(presets[0], preset("", "Same as work"));
            let defaults = presets
                .iter()
                .filter(|preset| preset.id.is_empty() || preset.id == Model::Default.as_str());
            assert_eq!(defaults.count(), 1, "{backend:?}");
        }
    }

    #[test]
    fn a_typed_model_is_marked_as_not_a_preset() {
        let typed = ModelPicker::new(model_presets(AgentBackend::Codex), "o9-mini".into());
        assert!(!typed.current_is_preset);
        let preset = ModelPicker::new(model_presets(AgentBackend::Codex), String::new());
        assert!(preset.current_is_preset);
    }
}
