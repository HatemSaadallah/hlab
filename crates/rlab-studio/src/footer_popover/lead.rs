//! The Lead popover: the project lead's backend and its own model, kept apart from the
//! model substeps use.

use std::rc::Rc;

use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::{AgentCommand, LEAD_ID};
use rlab_core::project::settings;
use rlab_core::types::{AgentBackend, Model};

use super::{model_presets, section};
use crate::Studio;

impl Studio {
    pub(super) fn lead_popover(&self, muted: Hsla, cx: &mut Context<Self>) -> Div {
        let (backend, _) = self.agent_badge(Some(LEAD_ID));
        let pick_backend = Rc::new(
            |studio: &mut Studio, backend, window: &mut Window, cx: &mut Context<Studio>| {
                studio.workspace.set_substep_backend(LEAD_ID, backend);
                studio.reload_status_bar();
                studio.reset_model_input(window, cx);
                cx.notify();
            },
        );
        let current = self.lead_model_value();
        let pick_model = Rc::new(
            move |studio: &mut Studio, value: &str, cx: &mut Context<Studio>| {
                studio.apply_lead_model(backend, value, cx);
            },
        );
        // Blank means "use the work model", so the backend's own blank default is left out.
        let mut presets = vec![(String::new(), "Same as work".to_string())];
        presets.extend(
            model_presets(backend)
                .into_iter()
                .filter(|(id, _)| !id.is_empty()),
        );
        div()
            .v_flex()
            .gap_2()
            .child(section("Lead backend", muted))
            .child(self.backend_buttons("lead", backend, pick_backend, cx))
            .child(section(
                "Lead model (only the lead; substeps keep theirs)",
                muted,
            ))
            .child(self.model_picker("lead", presets, &current, pick_model, cx))
    }

    /// The lead's own model on the backend it runs on; blank when it uses the work model.
    pub(super) fn lead_model_value(&self) -> String {
        let (backend, _) = self.agent_badge(Some(LEAD_ID));
        let Some(agents) = &self.status_bar.agents else {
            return String::new();
        };
        let lead = &agents.lead;
        match backend {
            AgentBackend::Claude => lead.model.as_ref().map(|m| m.as_str().to_string()),
            AgentBackend::Codex => lead.codex_model.clone(),
            AgentBackend::Agy => lead.agy_model.clone(),
        }
        .unwrap_or_default()
    }

    /// Save the lead's own model and switch the running lead to it.
    fn apply_lead_model(&mut self, backend: AgentBackend, value: &str, cx: &mut Context<Self>) {
        let Some(mut agents) = self.agent_settings_for_edit() else {
            cx.notify();
            return;
        };
        let value = value.trim();
        let optional = (!value.is_empty()).then(|| value.to_string());
        match backend {
            AgentBackend::Claude => agents.lead.model = optional.as_deref().map(Model::parse),
            AgentBackend::Codex => agents.lead.codex_model = optional,
            AgentBackend::Agy => agents.lead.agy_model = optional,
        }
        if let Err(err) = settings::save_lead_models(&self.workspace.root, &agents.lead) {
            self.workspace.error = Some(err.to_string());
            cx.notify();
            return;
        }
        self.reload_status_bar();
        let lead_on_backend = self
            .workspace
            .agents
            .live
            .get(LEAD_ID)
            .is_some_and(|live| live.backend() == backend);
        if lead_on_backend {
            let command = match backend {
                AgentBackend::Claude => AgentCommand::SwitchModel(agents.claude_model_for(LEAD_ID)),
                AgentBackend::Codex => {
                    AgentCommand::SwitchBackendModel(agents.codex_model_for(LEAD_ID))
                }
                AgentBackend::Agy => {
                    AgentCommand::SwitchBackendModel(agents.agy_model_for(LEAD_ID))
                }
            };
            self.workspace.command(LEAD_ID, command);
        }
        cx.notify();
    }
}
