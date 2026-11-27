//! The Core checker tab: turning independent checks on or off, and the first checker's
//! backend and model.

use gpui_kit::{
    component::{button::*, input::Input, *},
    *,
};
use rlab_core::checker::config::{
    CHECKER_BACKENDS, DEFAULT_CHECKER, ProjectChecks, save_primary_checker,
};
use rlab_core::project::layout;
use rlab_core::types::CheckerBackend;

use super::SettingsPanel;
use crate::Studio;

/// The program a checker backend runs, as the Settings tab names it.
fn checker_program(backend: CheckerBackend) -> &'static str {
    match backend {
        CheckerBackend::Codex => "Codex CLI",
        CheckerBackend::Claude => "Claude Code",
        CheckerBackend::Agy => "AGY CLI",
        CheckerBackend::Command => "Custom command",
    }
}

impl SettingsPanel {
    pub(super) fn load_checker_settings(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        self.checker_name = DEFAULT_CHECKER.into();
        self.checker_backend = CheckerBackend::default();
        self.checks_enabled = Ok(true);
        self.checker_model.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        let Some(root) = self.project_root.as_deref() else {
            return;
        };
        let checks = match ProjectChecks::load(root) {
            Ok(checks) => checks,
            Err(error) => {
                let error = format!("Cannot read the checker settings: {error}");
                self.message = Some((error.clone(), true));
                self.checks_enabled = Err(error);
                return;
            }
        };
        self.checks_enabled = Ok(checks.check.enabled);
        match checks.selected() {
            Ok(selected) => {
                if let Some((name, config)) = selected.first() {
                    self.checker_name = name.clone();
                    self.checker_backend = config.backend;
                    let model = config.model.clone().unwrap_or_default();
                    self.checker_model.update(cx, |state, cx| {
                        state.set_value(model, window, cx);
                    });
                }
            }
            Err(error) => self.message = Some((error.to_string(), true)),
        }
    }

    pub(super) fn checker_tab(&self, cx: &mut Context<Studio>) -> Stateful<Div> {
        let Some(root) = self.project_root.as_ref() else {
            return div()
                .id("settings-checker")
                .p_4()
                .child("Open a research project to choose its core checker.");
        };
        div()
            .id("settings-checker")
            .v_flex()
            .gap_3()
            .p_4()
            .overflow_y_scroll()
            .child(div().text_lg().child("Core checker"))
            .child(self.checks_toggle(cx))
            .child(div().text_xs().child(
                "Off: substeps count as done without a check, recorded as skipped in the decision log. You can also skip a single check from the substep's activity.",
            ))
            .child(div().text_sm().child(format!(
                "Editing the first selected checker: {}",
                self.checker_name
            )))
            .child(div().text_sm().child("Backend"))
            .child(self.checker_backends(cx))
            .child(
                div()
                    .text_sm()
                    .child("Checker model (optional)")
                    .child(Input::new(&self.checker_model)),
            )
            .child(div().text_xs().child(
                "A blank model uses the CLI default. Custom-command details remain in .rlab/rlab.toml.",
            ))
            .child(
                Button::new("save-checker-settings")
                    .primary()
                    .label("Save core checker")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.save_checker_settings(window, cx);
                    })),
            )
            .child(div().text_xs().child(format!(
                "Project config: {}",
                layout::config_path(root).display()
            )))
    }

    fn checker_backends(&self, cx: &mut Context<Studio>) -> Div {
        let mut backends = div().h_flex().gap_2().flex_wrap();
        for backend in CHECKER_BACKENDS {
            let label = checker_program(backend);
            let button = Button::new(SharedString::from(format!("checker-{label}"))).label(label);
            let button = if self.checker_backend == backend {
                button.primary()
            } else {
                button
            };
            backends = backends.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.settings.checker_backend = backend;
                cx.notify();
            })));
        }
        backends
    }

    /// On/off for independent checks; disabled while the checker settings are unreadable.
    fn checks_toggle(&self, cx: &mut Context<Studio>) -> Button {
        let (enabled, readable) = match &self.checks_enabled {
            Ok(enabled) => (*enabled, true),
            Err(_) => (true, false),
        };
        let label = if !readable {
            "Independent checks: settings unreadable"
        } else if enabled {
            "Independent checks: on"
        } else {
            "Independent checks: off"
        };
        let toggle = Button::new("checks-enabled")
            .label(label)
            .disabled(!readable)
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.settings.save_checks_enabled(!enabled);
                cx.notify();
            }));
        if enabled && readable {
            toggle.primary()
        } else {
            toggle
        }
    }

    fn save_checks_enabled(&mut self, enabled: bool) {
        let Some(root) = self.project_root.as_deref() else {
            return;
        };
        self.message = Some(
            match rlab_core::project::settings::save_checks_enabled(root, enabled) {
                Ok(()) => {
                    self.checks_enabled = Ok(enabled);
                    ("Saved the check setting.".to_string(), false)
                }
                Err(err) => (err.to_string(), true),
            },
        );
    }

    /// Save the checker into the file on disk, which refuses a file it cannot parse.
    fn save_checker_settings(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let Some(root) = self.require_project(cx) else {
            return;
        };
        let model = self.checker_model.read(cx).value();
        let model = (!model.trim().is_empty()).then_some(model.as_str());
        let saved = save_primary_checker(&root, &self.checker_name, self.checker_backend, model);
        if let Err(error) = saved {
            self.message = Some((error.to_string(), true));
            cx.notify();
            return;
        }
        self.message = None;
        self.reload_project_toml(&root, window, cx);
        if self.message.is_none() {
            let program = checker_program(self.checker_backend);
            self.message = Some((format!("Saved {program} as the core checker."), false));
        }
        cx.notify();
    }
}
