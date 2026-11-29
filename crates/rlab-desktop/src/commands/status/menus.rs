//! What the Work, Lead and Checker popovers offer and which choice is current. Each says
//! what it changes (this substep, the project default, the lead) so a click is never a
//! surprise.

use rlab_core::agent::LEAD_ID;
use rlab_core::project::settings::AgentSettings;
use rlab_core::types::{AgentBackend, CheckerBackend};
use serde::Serialize;

use super::badge::{agent_badge, configured_model};
use super::cache::SettingsSnapshot;
use super::choices::{
    BackendChoice, BackendOption, CheckerBackendChoice, CheckerBackendOption, EffortChoice,
    EffortOption, PermissionChoice, PermissionOption, backend_options, checker_backend_options,
    effort_options, permission_options,
};
use super::facts::WorkspaceFacts;
use super::models::{ModelPicker, lead_presets, model_presets};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SubstepBackend {
    pub card_id: String,
    pub title: String,
    pub backend: BackendChoice,
    /// "Switches to Codex when this turn ends", while a switch waits.
    pub pending_switch: Option<String>,
    /// Its agent is in the middle of a turn: a new model can apply now or after it.
    pub working: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkMenu {
    /// Why nothing can be changed (the settings file is unreadable).
    pub blocked: Option<String>,
    pub backends: Vec<BackendOption>,
    /// The selected substep's own backend, when one is selected.
    pub substep: Option<SubstepBackend>,
    pub project_backend: BackendChoice,
    /// The backend whose work model the picker edits.
    pub model_backend: BackendChoice,
    pub model_backend_label: String,
    pub model: ModelPicker,
    /// Empty for AGY, which has no effort setting.
    pub efforts: Vec<EffortOption>,
    pub effort: EffortChoice,
    pub permissions: Vec<PermissionOption>,
    pub permission: PermissionChoice,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LeadMenu {
    pub blocked: Option<String>,
    pub backends: Vec<BackendOption>,
    pub backend: BackendChoice,
    pub backend_label: String,
    pub model: ModelPicker,
    /// What "Same as work" resolves to right now.
    pub work_model: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckerMenu {
    pub blocked: Option<String>,
    /// `None` when the settings could not be read.
    pub enabled: Option<bool>,
    /// The `[checkers.<name>]` table being edited.
    pub name: String,
    pub backends: Vec<CheckerBackendOption>,
    pub backend: CheckerBackendChoice,
    /// `None` for a custom command, which has no model.
    pub model: Option<ModelPicker>,
    /// What it runs now: "Codex · gpt-6.1-sol".
    pub summary: String,
    /// "Codex's own default · ChatGPT sign-in".
    pub detail: Option<String>,
    pub warning: Option<String>,
}

fn blocked(snapshot: &SettingsSnapshot) -> Option<String> {
    snapshot
        .error
        .as_ref()
        .map(|err| format!("Assay cannot read the project settings, so nothing here can be changed until the file is fixed: {err}"))
}

pub fn work_menu(facts: &WorkspaceFacts, snapshot: &SettingsSnapshot) -> WorkMenu {
    let defaults = AgentSettings::default();
    let agents = snapshot.agents.as_ref().unwrap_or(&defaults);
    let selected = facts.selected_substep();
    let backend: AgentBackend = agent_badge(facts, snapshot, selected.map(|(id, _)| id.as_str()))
        .backend
        .into();
    let substep = selected.map(|(card_id, title)| SubstepBackend {
        card_id: card_id.clone(),
        title: title.clone(),
        backend: backend.into(),
        pending_switch: facts
            .agent(card_id)
            .and_then(|agent| agent.pending_switch.clone()),
        working: facts.agent(card_id).is_some_and(|agent| agent.working),
    });
    let efforts = if backend == AgentBackend::Agy {
        Vec::new()
    } else {
        effort_options()
    };
    WorkMenu {
        blocked: blocked(snapshot),
        backends: backend_options(),
        substep,
        project_backend: agents.runs_on.into(),
        model_backend: backend.into(),
        model_backend_label: backend.label().to_string(),
        model: ModelPicker::new(model_presets(backend), work_model_value(agents, backend)),
        efforts,
        effort: agents.effort.into(),
        permissions: permission_options(),
        permission: agents.permission_mode.into(),
    }
}

/// The shared work model on `backend`, as the settings keep it.
fn work_model_value(agents: &AgentSettings, backend: AgentBackend) -> String {
    match backend {
        AgentBackend::Claude => agents.model.as_str().to_string(),
        AgentBackend::Codex => agents.codex_model.clone().unwrap_or_default(),
        AgentBackend::Agy => agents.agy_model.clone().unwrap_or_default(),
    }
}

pub fn lead_menu(facts: &WorkspaceFacts, snapshot: &SettingsSnapshot) -> LeadMenu {
    let defaults = AgentSettings::default();
    let agents = snapshot.agents.as_ref().unwrap_or(&defaults);
    let backend: AgentBackend = agent_badge(facts, snapshot, Some(LEAD_ID)).backend.into();
    let lead = &agents.lead;
    let current = match backend {
        AgentBackend::Claude => lead.model.as_ref().map(|m| m.as_str().to_string()),
        AgentBackend::Codex => lead.codex_model.clone(),
        AgentBackend::Agy => lead.agy_model.clone(),
    };
    // The model a substep (not the lead) would get on this backend.
    let work_model = configured_model(snapshot, backend, "");
    LeadMenu {
        blocked: blocked(snapshot),
        backends: backend_options(),
        backend: backend.into(),
        backend_label: backend.label().to_string(),
        model: ModelPicker::new(lead_presets(backend), current.unwrap_or_default()),
        work_model,
    }
}

/// The agent backend whose models a checker backend takes, if any.
pub fn models_of(backend: CheckerBackend) -> Option<AgentBackend> {
    match backend {
        CheckerBackend::Codex => Some(AgentBackend::Codex),
        CheckerBackend::Claude => Some(AgentBackend::Claude),
        CheckerBackend::Agy => Some(AgentBackend::Agy),
        CheckerBackend::Command => None,
    }
}

pub fn checker_menu(snapshot: &SettingsSnapshot) -> CheckerMenu {
    let summary = &snapshot.checker;
    let backend = summary.backend.unwrap_or_default();
    let current = summary.project_model.clone().unwrap_or_default();
    CheckerMenu {
        blocked: blocked(snapshot),
        enabled: summary.enabled,
        name: summary.name.clone(),
        backends: checker_backend_options(),
        backend: backend.into(),
        model: models_of(backend).map(|models| ModelPicker::new(model_presets(models), current)),
        summary: summary.label.clone(),
        detail: summary.detail.clone(),
        warning: summary.warning.clone(),
    }
}

#[cfg(test)]
mod tests {
    use rlab_core::types::{Effort, Model, PermissionMode};

    use super::super::checker::CheckerSummary;
    use super::super::facts::AgentFacts;
    use super::*;

    fn snapshot(agents: AgentSettings) -> SettingsSnapshot {
        SettingsSnapshot {
            agents: Some(agents),
            ..SettingsSnapshot::default()
        }
    }

    #[test]
    fn with_nothing_selected_the_work_menu_edits_the_project_default() {
        let agents = AgentSettings {
            runs_on: AgentBackend::Codex,
            codex_model: Some("gpt-6.1-sol".into()),
            ..AgentSettings::default()
        };
        let menu = work_menu(&WorkspaceFacts::default(), &snapshot(agents));
        assert_eq!(menu.substep, None);
        assert_eq!(menu.model_backend, BackendChoice::Codex);
        assert_eq!(menu.model.current, "gpt-6.1-sol");
        assert!(menu.model.current_is_preset);
        assert_eq!(menu.efforts.len(), Effort::ALL.len());
        assert_eq!(menu.effort, Effort::Default.into());
        assert_eq!(menu.permission, PermissionMode::AcceptEdits.into());
    }

    #[test]
    fn a_selected_substep_on_agy_has_no_effort_and_shows_a_waiting_switch() {
        let mut agents = AgentSettings::default();
        agents.substeps.insert("r1".into(), AgentBackend::Agy);
        let facts = WorkspaceFacts {
            selected: Some(("r1".into(), "Smoke run".into())),
            agents: vec![AgentFacts {
                card_id: "r1".into(),
                running: false,
                working: false,
                backend: AgentBackend::Claude,
                requested_model: None,
                running_model: None,
                pending_switch: Some("Switches to AGY when this turn ends".into()),
            }],
            ..WorkspaceFacts::default()
        };
        let menu = work_menu(&facts, &snapshot(agents));
        let substep = menu.substep.unwrap();
        assert_eq!(substep.backend, BackendChoice::Agy);
        assert!(substep.pending_switch.is_some());
        assert!(menu.efforts.is_empty());
    }

    #[test]
    fn the_lead_menu_shows_same_as_work_and_what_that_means() {
        let agents = AgentSettings {
            model: Model::Sonnet,
            ..AgentSettings::default()
        };
        let menu = lead_menu(&WorkspaceFacts::default(), &snapshot(agents));
        assert_eq!(menu.model.current, "");
        assert_eq!(menu.model.presets[0].label, "Same as work");
        assert_eq!(menu.work_model, "sonnet");
    }

    #[test]
    fn a_custom_command_checker_has_no_model_picker() {
        let settings = SettingsSnapshot {
            checker: CheckerSummary {
                name: "mine".into(),
                backend: Some(CheckerBackend::Command),
                enabled: Some(true),
                ..CheckerSummary::default()
            },
            ..SettingsSnapshot::default()
        };
        let menu = checker_menu(&settings);
        assert_eq!(menu.backend, CheckerBackendChoice::Command);
        assert_eq!(menu.model, None);
    }

    #[test]
    fn unreadable_settings_block_every_menu() {
        let settings = SettingsSnapshot {
            error: Some("expected `]`".into()),
            ..SettingsSnapshot::default()
        };
        assert!(
            work_menu(&WorkspaceFacts::default(), &settings)
                .blocked
                .is_some()
        );
        assert!(
            lead_menu(&WorkspaceFacts::default(), &settings)
                .blocked
                .is_some()
        );
        assert!(checker_menu(&settings).blocked.is_some());
    }
}
