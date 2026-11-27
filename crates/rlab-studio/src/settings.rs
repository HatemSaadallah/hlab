//! Project, Claude Code, MCP, and appearance settings.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::{
    base::{Dialog, DialogHandle, DialogPopup},
    component::{
        button::*,
        input::{Input, InputState, Textarea, TextareaState},
        *,
    },
    prelude::FluentBuilder as _,
    *,
};
use rlab_core::{
    agent::Usage,
    checker::config::ProjectChecks,
    project::layout,
    project::settings::{AgentPrefs, AgentSettings},
    types::{AgentBackend, CheckerBackend, Effort, Model, PermissionMode},
};
use serde_json::{Value, json};

use crate::Studio;
use crate::accounts::{self, AccountStatus, AccountsState};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SettingsTab {
    #[default]
    Agent,
    Checker,
    Mcp,
    Project,
    Targets,
    Appearance,
}

pub(super) struct SettingsPanel {
    pub(super) dialog: DialogHandle,
    tab: SettingsTab,
    project_root: Option<PathBuf>,
    shared: AgentSettings,
    personal: AgentPrefs,
    model: Entity<InputState>,
    codex_model: Entity<InputState>,
    agy_model: Entity<InputState>,
    accounts: AccountsState,
    checker_name: String,
    checker_backend: CheckerBackend,
    checker_model: Entity<InputState>,
    project_name: Entity<InputState>,
    api_key_command: Entity<InputState>,
    mcp_servers: Entity<TextareaState>,
    project_toml: Entity<TextareaState>,
    project_targets: Entity<TextareaState>,
    personal_targets: Entity<TextareaState>,
    message: Option<(String, bool)>,
}

impl SettingsPanel {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        Self {
            dialog: DialogHandle::new(false),
            tab: SettingsTab::default(),
            project_root: None,
            shared: AgentSettings::default(),
            personal: AgentPrefs::default(),
            model: cx.new(|cx| InputState::new(window, cx)),
            codex_model: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Optional model ID; blank uses your ChatGPT account default")
            }),
            agy_model: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Optional model ID; blank uses Antigravity default")
            }),
            accounts: AccountsState::default(),
            checker_name: "codex".into(),
            checker_backend: CheckerBackend::Codex,
            checker_model: cx.new(|cx| {
                InputState::new(window, cx).placeholder("Optional model ID; blank uses CLI default")
            }),
            project_name: cx.new(|cx| InputState::new(window, cx)),
            api_key_command: cx.new(|cx| {
                InputState::new(window, cx).placeholder("Command that prints the API key")
            }),
            mcp_servers: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder("{\n  \"filesystem\": {\n    \"command\": \"...\",\n    \"args\": []\n  }\n}")
                    .rows(12)
            }),
            project_toml: cx.new(|cx| TextareaState::new(window, cx).rows(18)),
            project_targets: cx.new(|cx| TextareaState::new(window, cx).rows(16)),
            personal_targets: cx.new(|cx| TextareaState::new(window, cx).rows(16)),
            message: None,
        }
    }

    pub(super) fn open(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Studio>) {
        self.load(root, window, cx);
        self.dialog.open(window, cx);
    }

    fn load(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Studio>) {
        self.message = None;
        self.project_root = rlab_app::projects::is_project(root).then(|| root.to_path_buf());
        self.accounts.refresh_all();
        self.shared = match self.project_root.as_deref() {
            Some(root) => match rlab_core::project::settings::load(root) {
                Ok(settings) => settings,
                Err(err) => {
                    self.message = Some((err.to_string(), true));
                    AgentSettings::default()
                }
            },
            None => AgentSettings::default(),
        };
        self.personal = rlab_core::project::settings::load_prefs();
        self.sync_inputs(window, cx);

        let project_toml = self
            .project_root
            .as_deref()
            .map(|root| read_optional(&layout::config_path(root)))
            .transpose();
        let project_name = match self.project_root.as_deref() {
            Some(root) => match rlab_core::project::settings::project_name(root) {
                Ok(name) => name.unwrap_or_else(|| rlab_app::projects::folder_name(root)),
                Err(error) => {
                    self.message = Some((error.to_string(), true));
                    rlab_app::projects::folder_name(root)
                }
            },
            None => String::new(),
        };
        self.project_name.update(cx, |state, cx| {
            state.set_value(project_name, window, cx);
        });
        self.load_checker_settings(window, cx);
        let project_targets = self
            .project_root
            .as_deref()
            .map(|root| read_optional(&rlab_core::runs::targets::project_targets_path(root)))
            .transpose();
        let personal_targets = rlab_core::runs::targets::targets_path()
            .map(|path| read_optional(&path))
            .transpose();

        self.set_text(&self.project_toml.clone(), project_toml, window, cx);
        self.set_text(&self.project_targets.clone(), project_targets, window, cx);
        self.set_text(&self.personal_targets.clone(), personal_targets, window, cx);
        let mcp_servers = serde_json::to_string_pretty(&self.personal.mcp_servers)
            .expect("JSON values in MCP settings are serializable");
        self.mcp_servers.update(cx, |state, cx| {
            state.set_value(mcp_servers, window, cx);
        });
    }

    fn load_checker_settings(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        self.checker_name = "codex".into();
        self.checker_backend = CheckerBackend::Codex;
        self.checker_model.update(cx, |state, cx| {
            state.set_value("", window, cx);
        });
        let Some(root) = self.project_root.as_deref() else {
            return;
        };
        match ProjectChecks::load(root).and_then(|checks| checks.selected()) {
            Ok(selected) => {
                if let Some((name, config)) = selected.first() {
                    self.checker_name = name.clone();
                    self.checker_backend = config.backend;
                    self.checker_model.update(cx, |state, cx| {
                        state.set_value(config.model.clone().unwrap_or_default(), window, cx);
                    });
                }
            }
            Err(error) => self.message = Some((error.to_string(), true)),
        }
    }

    fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let model = self.shared.model.as_str().to_string();
        self.model.update(cx, |state, cx| {
            state.set_value(model, window, cx);
        });
        let codex_model = self.shared.codex_model.clone().unwrap_or_default();
        self.codex_model.update(cx, |state, cx| {
            state.set_value(codex_model, window, cx);
        });
        let agy_model = self.shared.agy_model.clone().unwrap_or_default();
        self.agy_model.update(cx, |state, cx| {
            state.set_value(agy_model, window, cx);
        });
        let api_key_command = self.personal.api_key_command.clone();
        self.api_key_command.update(cx, |state, cx| {
            state.set_value(api_key_command, window, cx);
        });
    }

    fn set_text(
        &mut self,
        field: &Entity<TextareaState>,
        text: Result<Option<String>, String>,
        window: &mut Window,
        cx: &mut Context<Studio>,
    ) {
        match text {
            Ok(text) => {
                let text = text.unwrap_or_default();
                field.update(cx, |state, cx| state.set_value(text, window, cx));
            }
            Err(error) => {
                self.message = Some((error, true));
            }
        }
    }

    fn tabs(&self, cx: &mut Context<Studio>) -> Div {
        let mut tabs = div()
            .h_flex()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border);
        for (tab, label) in [
            (SettingsTab::Agent, "Agent"),
            (SettingsTab::Checker, "Core checker"),
            (SettingsTab::Mcp, "Claude MCP"),
            (SettingsTab::Project, "Project"),
            (SettingsTab::Targets, "Compute targets"),
            (SettingsTab::Appearance, "Appearance"),
        ] {
            let button = Button::new(label).label(label);
            let button = if tab == self.tab {
                button.primary()
            } else {
                button
            };
            tabs = tabs.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.settings.tab = tab;
                cx.notify();
            })));
        }
        tabs
    }

    fn agent_tab(&self, usage: Option<Usage>, cx: &mut Context<Studio>) -> Stateful<Div> {
        let mut panel = div()
            .id("settings-agent")
            .v_flex()
            .gap_4()
            .p_4()
            .overflow_y_scroll()
            .child(div().text_sm().child(
                "Project defaults are saved in .rlab/rlab.toml. Personal API-key and MCP settings stay in ~/.config/rlab.",
            ));

        let mut runs_on = div().h_flex().gap_2().flex_wrap();
        for (backend, label) in [
            (AgentBackend::Claude, "Claude Code"),
            (AgentBackend::Codex, "Codex"),
            (AgentBackend::Agy, "AGY"),
        ] {
            let selected = self.shared.runs_on == backend;
            let button = Button::new(SharedString::from(format!("runs-on-{}", backend.as_str())))
                .label(label);
            let button = if selected { button.primary() } else { button };
            runs_on = runs_on.child(button.on_click(cx.listener(move |studio, _, _, cx| {
                studio.settings.shared.runs_on = backend;
                cx.notify();
            })));
        }
        panel = panel
            .child(div().text_lg().child("Runs on"))
            .child(runs_on)
            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(
                "The agent that does substep work and leads the project. A substep can override it. Codex uses your ChatGPT sign-in; AGY uses Antigravity CLI; model and effort below apply to Claude.",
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
            );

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
        panel = panel
            .child(div().text_lg().child("Core model · Claude Code"))
            .child(div().text_sm().child("Model for new core-agent sessions"))
            .child(models)
            .child(
                div()
                    .text_sm()
                    .child("Choose an alias or enter a full model ID")
                    .child(Input::new(&self.model)),
            );
        panel = panel
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_lg().child("Accounts & sign-in"))
                    .child(
                        Button::new("accounts-refresh-all")
                            .small()
                            .ghost()
                            .label("Refresh all")
                            .on_click(cx.listener(|studio, _, _, cx| {
                                studio.settings.accounts.refresh_all();
                                studio.settings.message =
                                    Some(("Refreshed account status for all backends.".into(), false));
                                cx.notify();
                            })),
                    ),
            )
            .child(self.accounts_section(cx))
            .child(div().text_sm().child("Current Claude usage limits"))
            .child(if let Some(usage) = usage {
                crate::limit::usage_meters(&usage, cx)
            } else {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Usage circles appear after Claude reports limits for a session.")
            });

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
        panel = panel
            .child(div().text_sm().child("Effort"))
            .child(effort)
            .child(div().text_sm().child(
                "Higher effort spends more time reasoning and can use more of your usage limit.",
            ));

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
        panel = panel
            .child(div().text_sm().child("Permissions"))
            .child(permissions)
            .child(div().text_sm().child(format!(
                "Concurrent agent sessions: {}",
                self.shared.max_sessions
            )))
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(
                        Button::new("decrease-agent-sessions")
                            .label("−")
                            .disabled(self.shared.max_sessions <= 1)
                            .on_click(cx.listener(|studio, _, _, cx| {
                                studio.settings.shared.max_sessions =
                                    studio.settings.shared.max_sessions.saturating_sub(1).max(1);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("increase-agent-sessions")
                            .label("+")
                            .disabled(self.shared.max_sessions >= 8)
                            .on_click(cx.listener(|studio, _, _, cx| {
                                studio.settings.shared.max_sessions =
                                    (studio.settings.shared.max_sessions + 1).min(8);
                                cx.notify();
                            })),
                    ),
            )
            .child(div().text_sm().child("Billing"));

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
        panel = panel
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
            .child(
                Button::new("save-agent-settings")
                    .primary()
                    .label("Save agent settings")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.save_agent(window, cx);
                        studio.status_bar.invalidate();
                    })),
            );
        panel
    }

    fn accounts_section(&self, cx: &mut Context<Studio>) -> Div {
        div()
            .v_flex()
            .gap_2()
            .child(self.account_row(
                "claude",
                "Claude Code",
                &self.accounts.claude,
                true,
                cx,
            ))
            .child(self.account_row("codex", "Codex", &self.accounts.codex, true, cx))
            .child(self.account_row("agy", "AGY", &self.accounts.agy, false, cx))
    }

    fn account_row(
        &self,
        key: &'static str,
        label: &'static str,
        status: &AccountStatus,
        has_auth_actions: bool,
        cx: &mut Context<Studio>,
    ) -> Div {
        let theme = cx.theme();
        let dot_color = match status {
            AccountStatus::SignedIn { .. } => theme.success,
            AccountStatus::SignedOut => theme.warning,
            AccountStatus::Unavailable(_) => theme.danger,
        };
        let mut info = div()
            .v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().size(px(8.)).rounded_full().bg(dot_color))
                    .child(div().text_sm().font_semibold().child(label))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.foreground)
                            .truncate()
                            .child(status.headline()),
                    ),
            );
        if let Some(detail) = status.subline() {
            info = info.child(
                div()
                    .pl_4()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(detail.to_string()),
            );
        }
        let mut actions = div().h_flex().gap_2().items_center();
        if has_auth_actions {
            if status.is_signed_in() {
                actions = actions.child(
                    Button::new(SharedString::from(format!("{key}-auth-logout")))
                        .small()
                        .label("Log out")
                        .on_click(cx.listener(move |studio, _, _, cx| {
                            studio.settings.logout_account(key, cx);
                        })),
                );
            } else {
                actions = actions.child(
                    Button::new(SharedString::from(format!("{key}-auth-login")))
                        .small()
                        .primary()
                        .label("Log in")
                        .on_click(cx.listener(move |studio, _, _, cx| {
                            studio.settings.login_account(key, cx);
                        })),
                );
            }
        }
        actions = actions.child(
            Button::new(SharedString::from(format!("{key}-auth-refresh")))
                .small()
                .ghost()
                .label("Refresh")
                .on_click(cx.listener(move |studio, _, _, cx| {
                    studio.settings.refresh_account(key, cx);
                })),
        );
        div()
            .h_flex()
            .items_center()
            .gap_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .child(info)
            .child(actions)
    }

    fn login_account(&mut self, key: &str, cx: &mut Context<Studio>) {
        let result = match key {
            "claude" => accounts::start_claude_login(),
            "codex" => accounts::start_codex_login(),
            _ => return,
        };
        self.message = Some(match result {
            Ok(msg) => (msg, false),
            Err(err) => (err, true),
        });
        cx.notify();
    }

    fn logout_account(&mut self, key: &str, cx: &mut Context<Studio>) {
        let result = match key {
            "claude" => {
                let res = accounts::logout_claude();
                if res.is_ok() {
                    self.accounts.claude = AccountStatus::SignedOut;
                }
                res
            }
            "codex" => {
                let res = accounts::logout_codex();
                if res.is_ok() {
                    self.accounts.codex = AccountStatus::SignedOut;
                }
                res
            }
            _ => return,
        };
        self.message = Some(match result {
            Ok(msg) => (msg, false),
            Err(err) => (err, true),
        });
        cx.notify();
    }

    fn refresh_account(&mut self, key: &str, cx: &mut Context<Studio>) {
        let status = match key {
            "claude" => {
                self.accounts.claude = accounts::read_claude_account();
                &self.accounts.claude
            }
            "codex" => {
                self.accounts.codex = accounts::read_codex_account();
                &self.accounts.codex
            }
            _ => {
                self.accounts.agy = accounts::read_agy_account();
                &self.accounts.agy
            }
        };
        self.message = Some(match status {
            AccountStatus::Unavailable(err) => (err.clone(), true),
            _ => (format!("Refreshed {key} account status."), false),
        });
        cx.notify();
    }

    fn mcp_tab(&self, selected_card: Option<&str>, cx: &mut Context<Studio>) -> Stateful<Div> {
        let project = self
            .project_root
            .as_deref()
            .map_or_else(String::new, |path| path.display().to_string());
        let card = selected_card.unwrap_or("selected-substep");
        let config = json!({
            "mcpServers": {
                "rlab": {
                    "command": rlab_app::agents::live::rlab_binary().display().to_string(),
                    "args": ["mcp"],
                    "env": {
                        "RLAB_PROJECT": project,
                        "RLAB_CARD": card
                    }
                }
            }
        });
        div()
            .id("settings-mcp")
            .v_flex()
            .gap_3()
            .p_4()
            .overflow_y_scroll()
            .child(div().text_lg().child("Claude Code MCP servers"))
            .child(div().text_sm().child(
                "rlab injects its own MCP server into every Claude Code session. Add extra servers below; they are saved only in your personal settings and merged with rlab's session-specific configuration.",
            ))
            .child(div().text_sm().child(
                "Custom servers must be JSON objects with a command or URL. The name `rlab` is reserved.",
            ))
            .child(Textarea::new(&self.mcp_servers))
            .child(
                Button::new("save-mcp-settings")
                    .primary()
                    .label("Save MCP servers")
                    .on_click(cx.listener(|studio, _, _, cx| {
                        studio.settings.save_mcp_servers(cx);
                    })),
            )
            .child(div().text_sm().child("rlab's generated session configuration"))
            .child(
                div()
                    .rounded_md()
                    .p_3()
                    .bg(cx.theme().muted)
                    .child(format!("{config:#}")),
            )
    }

    fn checker_tab(&self, cx: &mut Context<Studio>) -> Stateful<Div> {
        let Some(root) = self.project_root.as_ref() else {
            return div()
                .id("settings-checker")
                .p_4()
                .child("Open a research project to choose its core checker.");
        };
        let mut backends = div().h_flex().gap_2().flex_wrap();
        for (backend, label) in [
            (CheckerBackend::Codex, "Codex CLI"),
            (CheckerBackend::Claude, "Claude Code"),
            (CheckerBackend::Agy, "AGY CLI"),
            (CheckerBackend::Command, "Custom command"),
        ] {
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
        let enabled = rlab_core::checker::config::ProjectChecks::load(root)
            .map(|checks| checks.check.enabled)
            .unwrap_or(true);
        let toggle_root = root.clone();
        let toggle = Button::new("checks-enabled")
            .label(if enabled {
                "Independent checks: on"
            } else {
                "Independent checks: off"
            })
            .on_click(cx.listener(move |studio, _, _, cx| {
                let saved =
                    rlab_core::project::settings::save_checks_enabled(&toggle_root, !enabled);
                studio.settings.message = Some(match saved {
                    Ok(()) => ("Saved the check setting.".to_string(), false),
                    Err(err) => (err.to_string(), true),
                });
                cx.notify();
            }));
        let toggle = if enabled { toggle.primary() } else { toggle };
        div()
            .id("settings-checker")
            .v_flex()
            .gap_3()
            .p_4()
            .overflow_y_scroll()
            .child(div().text_lg().child("Core checker"))
            .child(toggle)
            .child(div().text_xs().child(
                "Off: substeps count as done without a check, recorded as skipped in the decision log. You can also skip a single check from the substep's activity.",
            ))
            .child(div().text_sm().child(format!(
                "Editing the first selected checker: {}",
                self.checker_name
            )))
            .child(div().text_sm().child("Backend"))
            .child(backends)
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

    fn project_tab(&self, cx: &mut Context<Studio>) -> Stateful<Div> {
        let Some(root) = self.project_root.as_ref() else {
            return div()
                .id("settings-project")
                .p_4()
                .child("Open a research project to edit project settings.");
        };
        div()
            .id("settings-project")
            .v_flex()
            .gap_3()
            .p_4()
            .overflow_y_scroll()
            .child(div().text_sm().child(
                layout::config_path(root).display().to_string(),
            ))
            .child(div().text_sm().child("Project display name (folder unchanged)"))
            .child(Input::new(&self.project_name))
            .child(
                Button::new("save-project-name")
                    .label("Save project name")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.save_project_name(window, cx);
                    })),
            )
            .child(div().text_sm().child(
                "Edit the complete project config, including [check], [rules], and other project tables.",
            ))
            .child(Textarea::new(&self.project_toml))
            .child(
                Button::new("save-project-settings")
                    .primary()
                    .label("Save project config")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.save_project_config(window, cx);
                    })),
            )
    }

    fn targets_tab(&self, cx: &mut Context<Studio>) -> Stateful<Div> {
        let project_path = self
            .project_root
            .as_deref()
            .map(rlab_core::runs::targets::project_targets_path);
        let personal_path = rlab_core::runs::targets::targets_path();
        let mut panel = div()
            .id("settings-targets")
            .v_flex()
            .gap_3()
            .p_4()
            .overflow_y_scroll();
        if let Some(path) = project_path {
            panel = panel
                .child(div().text_sm().child(path.display().to_string()))
                .child(Textarea::new(&self.project_targets))
                .child(
                    Button::new("save-project-targets")
                        .label("Save project targets")
                        .on_click(cx.listener(|studio, _, _, cx| {
                            studio.settings.save_targets(true, cx);
                        })),
                );
        } else {
            panel = panel.child("Open a research project to edit project compute targets.");
        }
        if let Some(path) = personal_path {
            panel = panel
                .child(div().pt_3().text_sm().child(path.display().to_string()))
                .child(Textarea::new(&self.personal_targets))
                .child(
                    Button::new("save-personal-targets")
                        .label("Save personal targets")
                        .on_click(cx.listener(|studio, _, _, cx| {
                            studio.settings.save_targets(false, cx);
                        })),
                );
        } else {
            panel = panel.child("Personal targets require HOME or XDG_CONFIG_HOME.");
        }
        panel
    }

    fn save_agent(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let Some(root) = self.project_root.as_deref() else {
            self.message = Some(("Open a research project first.".into(), true));
            cx.notify();
            return;
        };
        let model = self.model.read(cx).value().trim().to_string();
        let key_command = self.api_key_command.read(cx).value().trim().to_string();
        if model.is_empty() {
            self.message = Some(("Enter a model alias or model ID.".into(), true));
            cx.notify();
            return;
        }
        if self.shared.use_api_key && key_command.is_empty() {
            self.message = Some((
                "Set a personal API-key helper command before selecting API billing.".into(),
                true,
            ));
            cx.notify();
            return;
        }

        let mut shared = self.shared.clone();
        shared.model = Model::parse(&model);
        let codex_model = self.codex_model.read(cx).value().trim().to_string();
        shared.codex_model = (!codex_model.is_empty()).then_some(codex_model);
        let agy_model = self.agy_model.read(cx).value().trim().to_string();
        shared.agy_model = (!agy_model.is_empty()).then_some(agy_model);
        if let Err(err) = rlab_core::project::settings::save_agents(root, &shared) {
            self.message = Some((err.to_string(), true));
            cx.notify();
            return;
        }
        self.shared = shared;

        let mut personal = self.personal.clone();
        personal.use_api_key = self.shared.use_api_key;
        personal.api_key_command = key_command;
        if let Err(err) = rlab_core::project::settings::save_prefs(&personal) {
            self.message = Some((
                format!("Project settings saved, but personal settings failed: {err}"),
                true,
            ));
            cx.notify();
            return;
        }
        self.personal = personal;
        match read_optional(&layout::config_path(root)) {
            Ok(project_config) => {
                self.set_text(
                    &self.project_toml.clone(),
                    Ok(Some(project_config)),
                    window,
                    cx,
                );
                self.message = Some((
                    "Saved. New agent sessions will use these settings.".into(),
                    false,
                ));
            }
            Err(error) => self.message = Some((error, true)),
        }
        cx.notify();
    }

    fn save_mcp_servers(&mut self, cx: &mut Context<Studio>) {
        let text = self.mcp_servers.read(cx).value();
        let servers = match serde_json::from_str::<BTreeMap<String, Value>>(&text) {
            Ok(servers) => servers,
            Err(err) => {
                self.message = Some((format!("Invalid MCP JSON: {err}"), true));
                cx.notify();
                return;
            }
        };
        if let Some(name) = servers
            .keys()
            .find(|name| name.trim().is_empty() || *name == "rlab")
        {
            self.message = Some((
                format!("MCP server name `{name}` is empty or reserved."),
                true,
            ));
            cx.notify();
            return;
        }
        for (name, server) in &servers {
            let valid =
                server.is_object() && (server["command"].is_string() || server["url"].is_string());
            if !valid {
                self.message = Some((
                    format!(
                        "MCP server `{name}` needs an object with a string `command` or `url`."
                    ),
                    true,
                ));
                cx.notify();
                return;
            }
        }
        let previous = std::mem::replace(&mut self.personal.mcp_servers, servers);
        if let Err(err) = rlab_core::project::settings::save_prefs(&self.personal) {
            self.personal.mcp_servers = previous;
            self.message = Some((err.to_string(), true));
        } else {
            self.message = Some(("Saved personal Claude MCP settings.".into(), false));
        }
        cx.notify();
    }

    fn save_project_config(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let Some(root) = self.project_root.clone() else {
            self.message = Some(("Open a research project first.".into(), true));
            cx.notify();
            return;
        };
        let path = layout::config_path(&root);
        let text = self.project_toml.read(cx).value();
        if self.save_toml(&path, &text) {
            match rlab_core::project::settings::load(&root) {
                Ok(settings) => {
                    self.shared = settings;
                    self.sync_inputs(window, cx);
                }
                Err(err) => self.message = Some((err.to_string(), true)),
            }
            self.load_checker_settings(window, cx);
            match rlab_core::project::settings::project_name(&root) {
                Ok(name) => self.project_name.update(cx, |state, cx| {
                    state.set_value(
                        name.unwrap_or_else(|| rlab_app::projects::folder_name(&root)),
                        window,
                        cx,
                    );
                }),
                Err(error) => self.message = Some((error.to_string(), true)),
            }
        }
        cx.notify();
    }

    fn save_project_name(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let Some(root) = self.project_root.clone() else {
            self.message = Some(("Open a research project first.".into(), true));
            cx.notify();
            return;
        };
        let name = self.project_name.read(cx).value();
        let source = self.project_toml.read(cx).value();
        let updated = match rlab_core::project::settings::with_project_name(&source, &name) {
            Ok(updated) => updated,
            Err(error) => {
                self.message = Some((error, true));
                cx.notify();
                return;
            }
        };
        if self.save_toml(&layout::config_path(&root), &updated) {
            self.project_toml.update(cx, |state, cx| {
                state.set_value(updated, window, cx);
            });
            self.message = Some(("Saved project display name.".into(), false));
        }
        cx.notify();
    }

    fn save_checker_settings(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let Some(root) = self.project_root.clone() else {
            self.message = Some(("Open a research project first.".into(), true));
            cx.notify();
            return;
        };
        let model = self.checker_model.read(cx).value();
        let model = (!model.trim().is_empty()).then_some(model.as_str());
        let source = self.project_toml.read(cx).value();
        let updated = match rlab_core::checker::config::with_primary_checker(
            &source,
            &self.checker_name,
            self.checker_backend,
            model,
        ) {
            Ok(updated) => updated,
            Err(error) => {
                self.message = Some((error, true));
                cx.notify();
                return;
            }
        };
        if self.save_toml(&layout::config_path(&root), &updated) {
            self.project_toml.update(cx, |state, cx| {
                state.set_value(updated, window, cx);
            });
            let backend = match self.checker_backend {
                CheckerBackend::Codex => "Codex CLI",
                CheckerBackend::Claude => "Claude Code",
                CheckerBackend::Agy => "AGY CLI",
                CheckerBackend::Command => "custom command",
            };
            self.message = Some((format!("Saved {backend} as the core checker."), false));
        }
        cx.notify();
    }

    fn save_targets(&mut self, project: bool, cx: &mut Context<Studio>) {
        let path = if project {
            self.project_root
                .as_deref()
                .map(rlab_core::runs::targets::project_targets_path)
        } else {
            rlab_core::runs::targets::targets_path()
        };
        let Some(path) = path else {
            self.message = Some(("Could not locate the targets settings path.".into(), true));
            cx.notify();
            return;
        };
        let text = if project {
            self.project_targets.read(cx).value()
        } else {
            self.personal_targets.read(cx).value()
        };
        self.save_toml(&path, &text);
        cx.notify();
    }

    fn save_toml(&mut self, path: &Path, text: &str) -> bool {
        if let Err(err) = rlab_core::project::settings::validate_toml(text) {
            self.message = Some((format!("Not saved: invalid TOML: {err}"), true));
            return false;
        }
        let Some(parent) = path.parent() else {
            self.message = Some((
                format!("Could not determine parent folder for {}.", path.display()),
                true,
            ));
            return false;
        };
        if let Err(err) = fs::create_dir_all(parent) {
            self.message = Some((
                format!("Could not create {}: {err}", parent.display()),
                true,
            ));
            return false;
        }
        match rlab_core::util::fs::write_atomic(path, text) {
            Ok(()) => {
                self.message = Some((format!("Saved {}.", path.display()), false));
                true
            }
            Err(err) => {
                self.message = Some((format!("Could not save {}: {err}", path.display()), true));
                false
            }
        }
    }
}

fn read_optional(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(format!("Could not read {}: {err}", path.display())),
    }
}

impl Studio {
    pub(super) fn settings_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let viewport = window.viewport_size();
        let (background, sidebar, border, danger, primary) = {
            let theme = cx.theme();
            (
                theme.background,
                theme.sidebar,
                theme.border,
                theme.danger,
                theme.primary,
            )
        };
        let selected_card = self.workspace.selection.card.clone();
        let usage = self
            .workspace
            .agents
            .live
            .values()
            .find_map(|live| live.usage);
        let body = match self.settings.tab {
            SettingsTab::Agent => self.settings.agent_tab(usage, cx).into_any_element(),
            SettingsTab::Checker => self.settings.checker_tab(cx).into_any_element(),
            SettingsTab::Mcp => self
                .settings
                .mcp_tab(selected_card.as_deref(), cx)
                .into_any_element(),
            SettingsTab::Project => self.settings.project_tab(cx).into_any_element(),
            SettingsTab::Targets => self.settings.targets_tab(cx).into_any_element(),
            SettingsTab::Appearance => self.appearance_panel(cx).into_any_element(),
        };
        let tabs = self.settings.tabs(cx);
        let message = self.settings.message.clone();
        let handle = self.settings.dialog.clone();
        let header = div()
            .h_flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(border)
            .child(div().text_xl().child("Settings"))
            .child(
                Button::new("close-settings")
                    .label("Close")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.dialog.close(window, cx);
                        cx.notify();
                    })),
            );
        let footer = div()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(border)
            .when_some(message, |this, (text, error)| {
                this.child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(if error { danger } else { primary })
                        .child(text),
                )
            })
            .child(
                Button::new("settings-done")
                    .primary()
                    .label("Done")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.dialog.close(window, cx);
                        cx.notify();
                    })),
            );
        Dialog::new(cx)
            .handle(handle)
            .accessibility_label("Settings")
            .backdrop(div().size_full().bg(background.opacity(0.68)))
            .popup(
                DialogPopup::new()
                    .v_flex()
                    .w(px(960.))
                    .h(px(680.))
                    .max_w(viewport.width - px(48.))
                    .max_h(viewport.height - px(48.))
                    .rounded_lg()
                    .border_1()
                    .border_color(border)
                    .bg(sidebar)
                    .child(header)
                    .child(tabs)
                    .child(
                        div()
                            .id("settings-content")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(body),
                    )
                    .child(footer),
            )
    }
}
