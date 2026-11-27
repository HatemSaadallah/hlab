//! The Checker popover: independent checks on or off, and the first checker's backend
//! and model, with a warning when the model is a backend default rlab cannot verify.

use std::rc::Rc;

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rlab_core::checker::config::{CHECKER_BACKENDS, backend_label, save_primary_checker};
use rlab_core::project::settings;
use rlab_core::types::{AgentBackend, CheckerBackend};

use super::{model_presets, section};
use crate::Studio;
use crate::status_bar::CheckerSummary;

/// The agent backend whose models a checker backend takes, if any.
fn models_of(backend: CheckerBackend) -> Option<AgentBackend> {
    match backend {
        CheckerBackend::Codex => Some(AgentBackend::Codex),
        CheckerBackend::Claude => Some(AgentBackend::Claude),
        CheckerBackend::Agy => Some(AgentBackend::Agy),
        CheckerBackend::Command => None,
    }
}

impl Studio {
    pub(super) fn checker_popover(&self, muted: Hsla, cx: &mut Context<Self>) -> Div {
        let summary = self.status_bar.checker.clone();
        let enabled = self
            .status_bar
            .checks
            .as_ref()
            .is_none_or(|checks| checks.check.enabled);
        let backend = summary.backend.unwrap_or_default();
        let body = div()
            .v_flex()
            .gap_2()
            .child(section("Independent checks", muted))
            .child(self.checks_toggle(enabled, cx))
            .child(section("Backend", muted))
            .child(self.checker_backend_row(
                &summary.name,
                backend,
                summary.project_model.clone(),
                cx,
            ));
        let body = body.children(self.checker_model_section(&summary, backend, muted, cx));
        body.children(summary.warning.map(|warning| {
            div()
                .text_xs()
                .text_color(cx.theme().warning)
                .child(warning)
        }))
    }

    /// The model picker for backends that take a model (not a custom command).
    fn checker_model_section(
        &self,
        summary: &CheckerSummary,
        backend: CheckerBackend,
        muted: Hsla,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let agent_backend = models_of(backend)?;
        let name = summary.name.clone();
        let pick = Rc::new(
            move |studio: &mut Studio, value: &str, cx: &mut Context<Studio>| {
                studio.save_checker(&name, backend, Some(value), cx);
            },
        );
        let current = summary.project_model.clone().unwrap_or_default();
        let presets = model_presets(agent_backend);
        Some(
            div()
                .v_flex()
                .gap_2()
                .child(section("Checker model", muted))
                .child(self.model_picker("check", presets, &current, pick, cx)),
        )
    }

    fn checks_toggle(&self, enabled: bool, cx: &mut Context<Self>) -> Div {
        let on = Button::new("f-check-on")
            .small()
            .label("On")
            .when(enabled, Button::primary)
            .on_click(cx.listener(|studio, _, _, cx| studio.set_checks_enabled(true, cx)));
        let off = Button::new("f-check-off")
            .small()
            .label("Off")
            .when(!enabled, Button::primary)
            .on_click(cx.listener(|studio, _, _, cx| studio.set_checks_enabled(false, cx)));
        div().h_flex().gap_1().child(on).child(off)
    }

    fn checker_backend_row(
        &self,
        name: &str,
        current: CheckerBackend,
        model: Option<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut row = div().h_flex().gap_1().flex_wrap();
        for backend in CHECKER_BACKENDS {
            let label = backend_label(backend);
            let button = Button::new(SharedString::from(format!("f-check-b-{label}")))
                .small()
                .label(label);
            let button = if backend == current {
                button.primary()
            } else {
                button
            };
            let name = name.to_string();
            // A model only carries over within the same backend.
            let keep = model.clone().filter(|_| backend == current);
            row = row.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.save_checker(&name, backend, keep.as_deref(), cx);
            })));
        }
        row
    }

    fn set_checks_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Err(err) = settings::save_checks_enabled(&self.workspace.root, enabled) {
            self.workspace.error = Some(err.to_string());
        }
        self.reload_status_bar();
        cx.notify();
    }

    fn save_checker(
        &mut self,
        name: &str,
        backend: CheckerBackend,
        model: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if let Err(err) = save_primary_checker(&self.workspace.root, name, backend, model) {
            self.workspace.error = Some(format!("Cannot change the checker: {err}"));
        }
        self.reload_status_bar();
        cx.notify();
    }
}
