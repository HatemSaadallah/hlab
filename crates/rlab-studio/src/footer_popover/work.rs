//! The Work popover: the selected substep's backend, the project's default backend, and
//! the work model, effort and permissions every substep shares.

use std::rc::Rc;

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::{AgentCommand, LEAD_ID};
use rlab_core::types::{AgentBackend, Effort, Model, PermissionMode};

use super::{model_presets, section};
use crate::Studio;

impl Studio {
    /// The selected card, unless it is the lead (which has its own popover).
    fn selected_substep(&self) -> Option<String> {
        self.workspace
            .selection
            .card
            .clone()
            .filter(|card| card != LEAD_ID)
    }

    pub(super) fn work_popover(&self, muted: Hsla, cx: &mut Context<Self>) -> Div {
        let (backend, _) = self.agent_badge(None);
        let mut body = div().v_flex().gap_2();
        if let Some(card) = self.selected_substep() {
            body = body
                .child(section("This substep runs on", muted))
                .child(self.substep_backend_row(&card, backend, cx))
                .children(self.pending_switch_note(&card, muted));
        }
        body.child(section(
            "Project default (substeps without their own choice)",
            muted,
        ))
        .child(self.project_backend_row(cx))
        .child(section("Work model (shared by all substeps)", muted))
        .child(self.work_model_picker(backend, cx))
        .child(section("Effort (Claude and Codex)", muted))
        .child(self.effort_row(backend, muted, cx))
        .child(section("Permissions (from each agent's next start)", muted))
        .child(self.permission_row(cx))
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .child("A working agent finishes its turn before a change applies."),
        )
    }

    fn substep_backend_row(
        &self,
        card: &str,
        current: AgentBackend,
        cx: &mut Context<Self>,
    ) -> Div {
        let card = card.to_string();
        let pick = Rc::new(
            move |studio: &mut Studio, backend, window: &mut Window, cx: &mut Context<Studio>| {
                studio.workspace.set_substep_backend(&card, backend);
                studio.reload_status_bar();
                studio.reset_model_input(window, cx);
                cx.notify();
            },
        );
        self.backend_buttons("work-card", current, pick, cx)
    }

    fn project_backend_row(&self, cx: &mut Context<Self>) -> Div {
        let current = self
            .status_bar
            .agents
            .as_ref()
            .map_or(AgentBackend::default(), |agents| agents.runs_on);
        let pick = Rc::new(
            |studio: &mut Studio, backend, window: &mut Window, cx: &mut Context<Studio>| {
                studio.workspace.set_project_backend(backend);
                studio.reload_status_bar();
                studio.reset_model_input(window, cx);
                cx.notify();
            },
        );
        self.backend_buttons("work-default", current, pick, cx)
    }

    /// "Switches to Codex when this turn ends", while a switch waits.
    fn pending_switch_note(&self, card: &str, muted: Hsla) -> Option<Div> {
        let deferred = self.workspace.agents.live.get(card)?.deferred.as_ref()?;
        Some(div().text_xs().text_color(muted).child(deferred.describe()))
    }

    /// The work model for the backend the selected substep (or the project) runs on.
    pub(super) fn work_model_value(&self) -> String {
        let (backend, _) = self.agent_badge(None);
        let Some(agents) = &self.status_bar.agents else {
            return String::new();
        };
        match backend {
            AgentBackend::Claude => agents.model.as_str().to_string(),
            AgentBackend::Codex => agents.codex_model.clone().unwrap_or_default(),
            AgentBackend::Agy => agents.agy_model.clone().unwrap_or_default(),
        }
    }

    fn work_model_picker(&self, backend: AgentBackend, cx: &mut Context<Self>) -> Div {
        let current = self.work_model_value();
        let pick = Rc::new(
            move |studio: &mut Studio, value: &str, cx: &mut Context<Studio>| {
                studio.apply_work_model(backend, value, cx);
            },
        );
        self.model_picker("work", model_presets(backend), &current, pick, cx)
    }

    /// Save the shared work model, and switch the selected substep's agent if it runs
    /// on that backend.
    fn apply_work_model(&mut self, backend: AgentBackend, value: &str, cx: &mut Context<Self>) {
        let trimmed = value.trim().to_string();
        let optional = (!trimmed.is_empty()).then_some(trimmed.clone());
        let saved = optional.clone();
        self.save_work_settings(
            move |agents| match backend {
                AgentBackend::Claude => agents.model = Model::parse(&trimmed),
                AgentBackend::Codex => agents.codex_model = saved,
                AgentBackend::Agy => agents.agy_model = saved,
            },
            cx,
        );
        let Some(card) = self.selected_substep() else {
            return;
        };
        let on_backend = self
            .workspace
            .agents
            .live
            .get(&card)
            .is_some_and(|live| live.backend() == backend);
        if on_backend {
            let command = match backend {
                AgentBackend::Claude => {
                    AgentCommand::SwitchModel(Model::parse(optional.as_deref().unwrap_or_default()))
                }
                AgentBackend::Codex | AgentBackend::Agy => {
                    AgentCommand::SwitchBackendModel(optional)
                }
            };
            self.workspace.command(&card, command);
        }
    }

    fn effort_row(&self, backend: AgentBackend, muted: Hsla, cx: &mut Context<Self>) -> Div {
        if backend == AgentBackend::Agy {
            return div()
                .text_xs()
                .text_color(muted)
                .child("AGY has no effort setting.");
        }
        let current = self
            .status_bar
            .agents
            .as_ref()
            .map_or(Effort::Default, |agents| agents.effort);
        let mut row = div().h_flex().gap_1().flex_wrap();
        for effort in Effort::ALL {
            let button = Button::new(SharedString::from(format!("f-work-e-{}", effort.as_str())))
                .small()
                .label(effort.label());
            let button = if effort == current {
                button.primary()
            } else {
                button
            };
            row = row.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.save_work_settings(|agents| agents.effort = effort, cx);
                if let Some(card) = studio.selected_substep() {
                    studio
                        .workspace
                        .command(&card, AgentCommand::SwitchEffort(effort));
                }
            })));
        }
        row
    }

    fn permission_row(&self, cx: &mut Context<Self>) -> Div {
        let current = self
            .status_bar
            .agents
            .as_ref()
            .map_or(PermissionMode::AcceptEdits, |agents| agents.permission_mode);
        let mut row = div().h_flex().gap_1().flex_wrap();
        for mode in PermissionMode::ALL {
            let button = Button::new(SharedString::from(format!("f-work-p-{}", mode.flag())))
                .small()
                .label(mode.label());
            let button = if mode == current {
                button.primary()
            } else {
                button
            };
            row = row.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.save_work_settings(|agents| agents.permission_mode = mode, cx);
            })));
        }
        row
    }
}
