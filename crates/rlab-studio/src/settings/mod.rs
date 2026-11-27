//! Project, agent, checker, MCP, compute-target and appearance settings, in one dialog
//! with a tab per area. Each tab and its save live in their own file.

mod account_rows;
mod agents;
mod checker;
mod mcp;
mod project;
mod targets;

use std::fs;
use std::path::{Path, PathBuf};

use gpui_kit::{
    base::{Dialog, DialogHandle, DialogPopup},
    component::{
        button::*,
        input::{InputState, TextareaState},
        *,
    },
    prelude::FluentBuilder as _,
    *,
};
use rlab_core::checker::config::DEFAULT_CHECKER;
use rlab_core::project::layout;
use rlab_core::project::settings::{AgentPrefs, AgentSettings};
use rlab_core::types::CheckerBackend;

use crate::Studio;
use crate::accounts::AccountsState;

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
    /// Why `[agents]` could not be read; saving the defaults over it would wipe it.
    shared_error: Option<String>,
    personal: AgentPrefs,
    model: Entity<InputState>,
    codex_model: Entity<InputState>,
    agy_model: Entity<InputState>,
    accounts: AccountsState,
    checker_name: String,
    checker_backend: CheckerBackend,
    checker_model: Entity<InputState>,
    /// Whether independent checks are on, or why the checker settings are unreadable.
    checks_enabled: Result<bool, String>,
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
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Studio>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let textarea = |rows: usize, window: &mut Window, cx: &mut Context<Studio>| {
            cx.new(|cx| TextareaState::new(window, cx).rows(rows))
        };
        Self {
            dialog: DialogHandle::new(false),
            tab: SettingsTab::default(),
            project_root: None,
            shared: AgentSettings::default(),
            shared_error: None,
            personal: AgentPrefs::default(),
            model: cx.new(|cx| InputState::new(window, cx)),
            codex_model: input(
                "Optional model ID; blank uses your ChatGPT account default",
                window,
                cx,
            ),
            agy_model: input("Optional model ID; blank uses Antigravity default", window, cx),
            accounts: AccountsState::default(),
            checker_name: DEFAULT_CHECKER.into(),
            checker_backend: CheckerBackend::default(),
            checker_model: input("Optional model ID; blank uses CLI default", window, cx),
            checks_enabled: Ok(true),
            project_name: cx.new(|cx| InputState::new(window, cx)),
            api_key_command: input("Command that prints the API key", window, cx),
            mcp_servers: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder("{\n  \"filesystem\": {\n    \"command\": \"...\",\n    \"args\": []\n  }\n}")
                    .rows(12)
            }),
            project_toml: textarea(18, window, cx),
            project_targets: textarea(16, window, cx),
            personal_targets: textarea(16, window, cx),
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
        self.load_agent_settings();
        self.personal = rlab_core::project::settings::load_prefs();
        self.sync_inputs(window, cx);
        self.load_project_name(window, cx);
        self.load_checker_settings(window, cx);
        self.load_texts(window, cx);
    }

    fn load_agent_settings(&mut self) {
        self.shared_error = None;
        self.shared = AgentSettings::default();
        let Some(root) = self.project_root.as_deref() else {
            return;
        };
        match rlab_core::project::settings::load(root) {
            Ok(settings) => self.shared = settings,
            Err(err) => {
                let error = format!("Cannot read the agent settings: {err}");
                self.message = Some((error.clone(), true));
                self.shared_error = Some(error);
            }
        }
    }

    /// The editable files: project config, compute targets and personal MCP servers.
    fn load_texts(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let root = self.project_root.clone();
        let project_toml = root
            .as_deref()
            .map(|root| read_optional(&layout::config_path(root)))
            .transpose();
        let project_targets = root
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

    fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let model = self.shared.model.as_str().to_string();
        let codex_model = self.shared.codex_model.clone().unwrap_or_default();
        let agy_model = self.shared.agy_model.clone().unwrap_or_default();
        let api_key_command = self.personal.api_key_command.clone();
        for (field, value) in [
            (&self.model, model),
            (&self.codex_model, codex_model),
            (&self.agy_model, agy_model),
            (&self.api_key_command, api_key_command),
        ] {
            field.update(cx, |state, cx| state.set_value(value, window, cx));
        }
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

    /// The project root, or `None` with a message asking for a project.
    fn require_project(&mut self, cx: &mut Context<Studio>) -> Option<PathBuf> {
        if self.project_root.is_none() {
            self.message = Some(("Open a research project first.".into(), true));
            cx.notify();
        }
        self.project_root.clone()
    }

    /// Show the project config as it is on disk now.
    fn reload_project_toml(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Studio>) {
        let text = read_optional(&layout::config_path(root)).map(Some);
        self.set_text(&self.project_toml.clone(), text, window, cx);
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
        let (background, sidebar, border) = {
            let theme = cx.theme();
            (theme.background, theme.sidebar, theme.border)
        };
        let body = self.settings_body(cx);
        let tabs = self.settings.tabs(cx);
        let header = self.settings_header(border, cx);
        let footer = self.settings_footer(border, cx);
        Dialog::new(cx)
            .handle(self.settings.dialog.clone())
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

    fn settings_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected_card = self.workspace.selection.card.clone();
        let usage = self
            .workspace
            .agents
            .live
            .values()
            .find_map(|live| live.usage);
        match self.settings.tab {
            SettingsTab::Agent => self.settings.agent_tab(usage, cx).into_any_element(),
            SettingsTab::Checker => self.settings.checker_tab(cx).into_any_element(),
            SettingsTab::Mcp => self
                .settings
                .mcp_tab(selected_card.as_deref(), cx)
                .into_any_element(),
            SettingsTab::Project => self.settings.project_tab(cx).into_any_element(),
            SettingsTab::Targets => self.settings.targets_tab(cx).into_any_element(),
            SettingsTab::Appearance => self.appearance_panel(cx).into_any_element(),
        }
    }

    fn settings_header(&self, border: Hsla, cx: &mut Context<Self>) -> Div {
        div()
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
            )
    }

    fn settings_footer(&self, border: Hsla, cx: &mut Context<Self>) -> Div {
        let (danger, primary) = (cx.theme().danger, cx.theme().primary);
        div()
            .h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(border)
            .when_some(self.settings.message.clone(), |this, (text, error)| {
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
            )
    }
}
