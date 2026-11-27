//! The Agent tab: which backend runs the work, models, effort, permissions, session
//! limit, accounts and billing, and saving them.

use gpui_kit::{
    component::{button::*, input::Input, *},
    prelude::FluentBuilder as _,
    *,
};
use rlab_core::agent::Usage;
use rlab_core::types::{AgentBackend, Effort, Model, PermissionMode};

use super::SettingsPanel;
use crate::Studio;

/// The most agent sessions the stepper allows at once.
const MAX_SESSIONS_LIMIT: usize = 8;

impl SettingsPanel {
    pub(super) fn agent_tab(
        &self,
        usage: Option<Usage>,
        cx: &mut Context<Studio>,
    ) -> Stateful<Div> {
        div()
            .id("settings-agent")
            .v_flex()
            .gap_4()
            .p_4()
            .overflow_y_scroll()
            .child(div().text_sm().child(
                "Project defaults are saved in .rlab/rlab.toml. Personal API-key and MCP settings stay in ~/.config/rlab.",
            ))
            .child(self.runs_on_section(cx))
            .child(self.claude_model_section(cx))
            .child(self.accounts_and_usage_section(usage, cx))
            .child(self.effort_section(cx))
            .child(self.permissions_section(cx))
            .child(self.sessions_section(cx))
            .child(self.billing_section(cx))
            .child(
                Button::new("save-agent-settings")
                    .primary()
                    .label("Save agent settings")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.save_agent(window, cx);
                        studio.status_bar.invalidate();
                    })),
            )
    }

    fn runs_on_section(&self, cx: &mut Context<Studio>) -> Div {
        let mut runs_on = div().h_flex().gap_2().flex_wrap();
        for backend in AgentBackend::ALL {
            let selected = self.shared.runs_on == backend;
            let button = Button::new(SharedString::from(format!("runs-on-{}", backend.as_str())))
                .label(backend.label());
            let button = if selected { button.primary() } else { button };
            runs_on = runs_on.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.settings.shared.runs_on = backend;
                cx.notify();
            })));
        }
        div()
            .v_flex()
            .gap_2()
            .child(div().text_lg().child("Runs on"))
            .child(runs_on)
            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(
                "The agent that does substep work and leads the project. A substep can override it. Codex uses your ChatGPT sign-in; AGY uses Antigravity CLI. The model below applies to Claude; effort applies to Claude and Codex (AGY has no effort setting).",
            ))
            .child(
                div()
                    .text_sm()
                    .child("Codex model (optional)")
                    .child(Input::new(&self.codex_model)),
            )
            .child(
                div()
                    .text_sm()
                    .child("AGY model (optional)")
                    .child(Input::new(&self.agy_model)),
            )
    }

    fn claude_model_section(&self, cx: &mut Context<Studio>) -> Div {
        let mut models = div().h_flex().gap_2().flex_wrap();
        for choice in Model::CHOICES {
            let model = choice.as_str().to_string();
            let selected = self.model.read(cx).value() == model.as_str();
            let button =
                Button::new(SharedString::from(format!("model-{model}"))).label(choice.label());
            let button = if selected { button.primary() } else { button };
            models = models.child(button.on_click(cx.listener(move |studio, _, window, cx| {
                studio.settings.model.update(cx, |state, cx| {
                    state.set_value(model.clone(), window, cx);
                });
                cx.notify();
            })));
        }
        div()
            .v_flex()
            .gap_2()
            .child(div().text_lg().child("Core model · Claude Code"))
            .child(div().text_sm().child("Model for new core-agent sessions"))
            .child(models)
            .child(
                div()
                    .text_sm()
                    .child("Choose an alias or enter a full model ID")
                    .child(Input::new(&self.model)),
            )
    }

    fn accounts_and_usage_section(&self, usage: Option<Usage>, cx: &mut Context<Studio>) -> Div {
        let refresh_all = Button::new("accounts-refresh-all")
            .small()
            .ghost()
            .label("Refresh all")
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.settings.accounts.refresh_all();
                studio.settings.message =
                    Some(("Refreshed account status for all backends.".into(), false));
                cx.notify();
            }));
        let usage = match usage {
            Some(usage) => crate::limit::usage_meters(&usage, cx),
            None => div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Usage circles appear after Claude reports limits for a session."),
        };
        div()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_lg().child("Accounts & sign-in"))
                    .child(refresh_all),
            )
            .child(self.accounts_section(cx))
            .child(div().text_sm().child("Current Claude usage limits"))
            .child(usage)
    }

    fn effort_section(&self, cx: &mut Context<Studio>) -> Div {
        let mut effort = div().h_flex().gap_2().flex_wrap();
        for value in Effort::ALL {
            let selected = self.shared.effort == value;
            let button = Button::new(SharedString::from(format!("effort-{}", value.as_str())))
                .label(value.label());
            let button = if selected { button.primary() } else { button };
            effort = effort.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.settings.shared.effort = value;
                cx.notify();
            })));
        }
        div()
            .v_flex()
            .gap_2()
            .child(div().text_sm().child("Effort · Claude and Codex"))
            .child(effort)
            .child(div().text_sm().child(
                "Higher effort spends more time reasoning and can use more of your usage limit. AGY has no effort setting.",
            ))
    }

    fn permissions_section(&self, cx: &mut Context<Studio>) -> Div {
        let mut permissions = div().h_flex().gap_2().flex_wrap();
        for mode in PermissionMode::ALL {
            let selected = self.shared.permission_mode == mode;
            let button = Button::new(SharedString::from(format!("permission-{}", mode.flag())))
                .label(mode.label());
            let button = if selected { button.primary() } else { button };
            permissions =
                permissions.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                    studio.settings.shared.permission_mode = mode;
                    cx.notify();
                })));
        }
        div()
            .v_flex()
            .gap_2()
            .child(div().text_sm().child("Permissions"))
            .child(permissions)
    }

    fn sessions_section(&self, cx: &mut Context<Studio>) -> Div {
        let sessions = self.shared.max_sessions;
        let fewer = Button::new("decrease-agent-sessions")
            .label("−")
            .disabled(sessions <= 1)
            .on_click(cx.listener(|studio, _, _, cx| {
                let shared = &mut studio.settings.shared;
                shared.max_sessions = shared.max_sessions.saturating_sub(1).max(1);
                cx.notify();
            }));
        let more = Button::new("increase-agent-sessions")
            .label("+")
            .disabled(sessions >= MAX_SESSIONS_LIMIT)
            .on_click(cx.listener(|studio, _, _, cx| {
                let shared = &mut studio.settings.shared;
                shared.max_sessions = (shared.max_sessions + 1).min(MAX_SESSIONS_LIMIT);
                cx.notify();
            }));
        div()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .child(format!("Concurrent agent sessions: {sessions}")),
            )
            .child(div().h_flex().gap_2().child(fewer).child(more))
    }

    fn billing_section(&self, cx: &mut Context<Studio>) -> Div {
        let subscription = Button::new("billing-subscription")
            .label("Claude subscription")
            .when(!self.shared.use_api_key, |button| button.primary())
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.settings.shared.use_api_key = false;
                cx.notify();
            }));
        let api = Button::new("billing-api-key")
            .label("Anthropic API key")
            .when(self.shared.use_api_key, |button| button.primary())
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.settings.shared.use_api_key = true;
                cx.notify();
            }));
        div()
            .v_flex()
            .gap_2()
            .child(div().text_sm().child("Billing"))
            .child(div().h_flex().gap_2().child(subscription).child(api))
            .child(
                div()
                    .text_sm()
                    .child("Personal API-key helper command")
                    .child(Input::new(&self.api_key_command)),
            )
            .child(div().text_xs().child(
                "The helper command prints the key when Claude starts. The key itself is never written to the project.",
            ))
    }

    fn save_agent(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let Some(root) = self.require_project(cx) else {
            return;
        };
        if let Err(error) = self.save_agent_settings(&root, cx) {
            self.message = Some((error, true));
            cx.notify();
            return;
        }
        self.message = None;
        self.reload_project_toml(&root, window, cx);
        if self.message.is_none() {
            self.message = Some((
                "Saved. New agent sessions will use these settings.".into(),
                false,
            ));
        }
        cx.notify();
    }

    /// Save the shared `[agents]` table, then the personal billing preferences.
    fn save_agent_settings(
        &mut self,
        root: &std::path::Path,
        cx: &mut Context<Studio>,
    ) -> Result<(), String> {
        if let Some(error) = &self.shared_error {
            return Err(format!(
                "Not saved, so the file is not overwritten with defaults. {error}"
            ));
        }
        let model = self.model.read(cx).value().trim().to_string();
        let key_command = self.api_key_command.read(cx).value().trim().to_string();
        if model.is_empty() {
            return Err("Enter a model alias or model ID.".into());
        }
        if self.shared.use_api_key && key_command.is_empty() {
            return Err(
                "Set a personal API-key helper command before selecting API billing.".into(),
            );
        }
        let optional = |text: String| (!text.is_empty()).then_some(text);
        let mut shared = self.shared.clone();
        shared.model = Model::parse(&model);
        shared.codex_model = optional(self.codex_model.read(cx).value().trim().to_string());
        shared.agy_model = optional(self.agy_model.read(cx).value().trim().to_string());
        rlab_core::project::settings::save_agents(root, &shared).map_err(|err| err.to_string())?;
        self.shared = shared;

        let mut personal = self.personal.clone();
        personal.use_api_key = self.shared.use_api_key;
        personal.api_key_command = key_command;
        rlab_core::project::settings::save_prefs(&personal).map_err(|err| {
            format!("Project settings saved, but personal settings failed: {err}")
        })?;
        self.personal = personal;
        Ok(())
    }
}
