//! Quick-edit popovers opened by clicking Work, Lead, or Checker in the footer status
//! bar: switch backend, model, effort, permission mode or independent checks immediately.

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rlab_app::agents::{AgentCommand, LEAD_ID};
use rlab_core::checker::config::with_primary_checker;
use rlab_core::project::settings::{self, AgentSettings};
use rlab_core::types::{AgentBackend, CheckerBackend, Effort, Model, PermissionMode};

use crate::Studio;
use crate::status_bar::FooterMenu;

const CODEX_MODELS: [(&str, &str); 2] = [("", "Account default"), ("gpt-6.1-sol", "gpt-6.1-sol")];
const AGY_MODELS: [(&str, &str); 5] = [
    ("", "Default"),
    ("gemini-4-neon-high", "Gemini 4 Neon"),
    ("gemini-4-carbon-high", "Gemini 4 Carbon"),
    ("gemini-3.8-flash-high", "Gemini 3.8 Flash"),
    ("claude-opus-5-5-high", "Claude Opus 5.5"),
];

impl Studio {
    pub(crate) fn toggle_footer_menu(
        &mut self,
        menu: FooterMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.status_bar.open == Some(menu) {
            self.status_bar.open = None;
            cx.notify();
            return;
        }
        self.status_bar.invalidate();
        self.refresh_status_bar();
        let current_model = self.current_menu_model(menu);
        self.status_bar
            .model_input
            .update(cx, |state, cx| state.set_value(current_model, window, cx));
        self.status_bar.open = Some(menu);
        cx.notify();
    }

    fn current_menu_model(&self, menu: FooterMenu) -> String {
        match menu {
            FooterMenu::Work | FooterMenu::Lead => {
                let target = (menu == FooterMenu::Lead).then_some(LEAD_ID);
                let (backend, _) = self.agent_badge(target);
                let Some(agents) = &self.status_bar.agents else {
                    return String::new();
                };
                match backend {
                    AgentBackend::Claude => agents.model.as_str().to_string(),
                    AgentBackend::Codex => agents.codex_model.clone().unwrap_or_default(),
                    AgentBackend::Agy => agents.agy_model.clone().unwrap_or_default(),
                }
            }
            FooterMenu::Checker => self
                .status_bar
                .checks
                .as_ref()
                .and_then(|checks| checks.selected().ok())
                .and_then(|list| list.first().and_then(|(_, c)| c.model.clone()))
                .unwrap_or_default(),
        }
    }

    pub fn footer_popover(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let menu = self.status_bar.open?;
        let theme = cx.theme();
        let (border, secondary, muted) = (theme.border, theme.secondary, theme.muted_foreground);
        let (title, left_offset, body) = match menu {
            FooterMenu::Work => ("Work agent", px(12.), self.work_popover(muted, cx)),
            FooterMenu::Lead => ("Project lead", px(260.), self.lead_popover(muted, cx)),
            FooterMenu::Checker => ("Independent checker", px(420.), self.checker_popover(muted, cx)),
        };
        let card = div()
            .id("footer-popover-card")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .v_flex()
            .gap_3()
            .w(px(420.))
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(border)
            .bg(secondary)
            .shadow_lg()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .child(div().flex_1().text_sm().font_semibold().child(title))
                    .child(
                        Button::new("footer-popover-close")
                            .ghost()
                            .small()
                            .label("Close")
                            .on_click(cx.listener(|studio, _, _, cx| {
                                studio.status_bar.open = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(body);
        Some(
            div()
                .id("footer-popover-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|studio, _, _, cx| {
                        studio.status_bar.open = None;
                        cx.notify();
                    }),
                )
                .child(div().absolute().bottom(px(34.)).left(left_offset).child(card)),
        )
    }

    fn work_popover(&self, muted: Hsla, cx: &mut Context<Self>) -> Div {
        let agents = self.status_bar.agents.clone().unwrap_or_default();
        let (active_backend, _) = self.agent_badge(None);
        let mut backends = div().h_flex().gap_1().flex_wrap();
        for backend in AgentBackend::ALL {
            let selected = active_backend == backend;
            let btn = Button::new(SharedString::from(format!("f-work-b-{}", backend.as_str())))
                .small()
                .label(backend.label());
            let btn = if selected { btn.primary() } else { btn };
            backends = backends.child(btn.on_click(cx.listener(move |studio, _, window, cx| {
                studio.apply_work_backend(backend, window, cx);
            })));
        }
        let mut efforts = div().h_flex().gap_1().flex_wrap();
        for effort in Effort::ALL {
            let selected = agents.effort == effort;
            let btn = Button::new(SharedString::from(format!("f-work-e-{}", effort.as_str())))
                .small()
                .label(effort.label());
            let btn = if selected { btn.primary() } else { btn };
            efforts = efforts.child(btn.on_click(cx.listener(move |studio, _, _, cx| {
                studio.save_work_settings(|s| s.effort = effort, cx);
                if let Some(card) = studio.workspace.selection.card.clone() {
                    studio.workspace.command(&card, AgentCommand::SwitchEffort(effort));
                }
            })));
        }
        let mut modes = div().h_flex().gap_1().flex_wrap();
        for mode in PermissionMode::ALL {
            let selected = agents.permission_mode == mode;
            let btn = Button::new(SharedString::from(format!("f-work-p-{}", mode.flag())))
                .small()
                .label(mode.label());
            let btn = if selected { btn.primary() } else { btn };
            modes = modes.child(btn.on_click(cx.listener(move |studio, _, _, cx| {
                studio.save_work_settings(|s| s.permission_mode = mode, cx);
            })));
        }
        div()
            .v_flex()
            .gap_2()
            .child(div().text_xs().text_color(muted).child("Backend"))
            .child(backends)
            .child(div().text_xs().text_color(muted).child("Model"))
            .child(self.backend_model_picker("work", active_backend, &agents, None, cx))
            .child(div().text_xs().text_color(muted).child("Effort"))
            .child(efforts)
            .child(div().text_xs().text_color(muted).child("Permissions"))
            .child(modes)
    }

    fn lead_popover(&self, muted: Hsla, cx: &mut Context<Self>) -> Div {
        let agents = self.status_bar.agents.clone().unwrap_or_default();
        let (lead_backend, _) = self.agent_badge(Some(LEAD_ID));
        let mut backends = div().h_flex().gap_1().flex_wrap();
        for backend in AgentBackend::ALL {
            let selected = lead_backend == backend;
            let btn = Button::new(SharedString::from(format!("f-lead-b-{}", backend.as_str())))
                .small()
                .label(backend.label());
            let btn = if selected { btn.primary() } else { btn };
            backends = backends.child(btn.on_click(cx.listener(move |studio, _, window, cx| {
                studio.workspace.set_substep_backend(LEAD_ID, backend);
                studio.status_bar.invalidate();
                studio.refresh_status_bar();
                let next_model = studio.current_menu_model(FooterMenu::Lead);
                studio
                    .status_bar
                    .model_input
                    .update(cx, |s, cx| s.set_value(next_model, window, cx));
                cx.notify();
            })));
        }
        div()
            .v_flex()
            .gap_2()
            .child(div().text_xs().text_color(muted).child("Lead backend"))
            .child(backends)
            .child(div().text_xs().text_color(muted).child("Model"))
            .child(self.backend_model_picker("lead", lead_backend, &agents, Some(LEAD_ID), cx))
    }

    fn checker_popover(&self, muted: Hsla, cx: &mut Context<Self>) -> Div {
        let checks = self.status_bar.checks.clone().unwrap_or_default();
        let enabled = checks.check.enabled;
        let (name, current_backend, current_model) = checks
            .selected()
            .ok()
            .and_then(|list| list.into_iter().next())
            .map_or_else(
                || ("codex".to_string(), CheckerBackend::Codex, None),
                |(name, cfg)| (name, cfg.backend, cfg.model),
            );
        let toggle = div()
            .h_flex()
            .gap_1()
            .child(
                Button::new("f-check-on")
                    .small()
                    .label("On")
                    .when(enabled, Button::primary)
                    .on_click(cx.listener(|studio, _, _, cx| {
                        studio.set_checks_enabled(true, cx);
                    })),
            )
            .child(
                Button::new("f-check-off")
                    .small()
                    .label("Off")
                    .when(!enabled, Button::primary)
                    .on_click(cx.listener(|studio, _, _, cx| {
                        studio.set_checks_enabled(false, cx);
                    })),
            );
        let mut backends = div().h_flex().gap_1().flex_wrap();
        for (backend, label) in [
            (CheckerBackend::Codex, "Codex"),
            (CheckerBackend::Claude, "Claude"),
            (CheckerBackend::Agy, "AGY"),
            (CheckerBackend::Command, "Command"),
        ] {
            let selected = current_backend == backend;
            let checker_name = name.clone();
            let model_now = current_model.clone();
            let btn = Button::new(SharedString::from(format!("f-check-b-{label}")))
                .small()
                .label(label);
            let btn = if selected { btn.primary() } else { btn };
            backends = backends.child(btn.on_click(cx.listener(move |studio, _, _, cx| {
                studio.save_checker(&checker_name, backend, model_now.as_deref(), cx);
            })));
        }
        let mut presets = div().h_flex().gap_1().flex_wrap();
        let choices: Vec<(&str, &str)> = match current_backend {
            CheckerBackend::Codex => CODEX_MODELS.to_vec(),
            CheckerBackend::Agy => AGY_MODELS.to_vec(),
            CheckerBackend::Claude => vec![
                ("", "Default"),
                ("fable", "Fable"),
                ("opus", "Opus"),
                ("sonnet", "Sonnet"),
                ("haiku", "Haiku"),
            ],
            CheckerBackend::Command => Vec::new(),
        };
        for (id, label) in choices {
            let selected = current_model.as_deref().unwrap_or("") == id;
            let checker_name = name.clone();
            let btn = Button::new(SharedString::from(format!("f-check-m-{label}")))
                .small()
                .label(label);
            let btn = if selected { btn.primary() } else { btn };
            presets = presets.child(btn.on_click(cx.listener(move |studio, _, window, cx| {
                studio
                    .status_bar
                    .model_input
                    .update(cx, |s, cx| s.set_value(id, window, cx));
                studio.save_checker(&checker_name, current_backend, Some(id), cx);
            })));
        }
        let apply_name = name.clone();
        div()
            .v_flex()
            .gap_2()
            .child(div().text_xs().text_color(muted).child("Independent checks"))
            .child(toggle)
            .child(div().text_xs().text_color(muted).child("Backend"))
            .child(backends)
            .child(div().text_xs().text_color(muted).child("Checker model"))
            .child(presets)
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.status_bar.model_input)))
                    .child(
                        Button::new("f-check-apply")
                            .small()
                            .primary()
                            .label("Apply")
                            .on_click(cx.listener(move |studio, _, _, cx| {
                                let typed =
                                    studio.status_bar.model_input.read(cx).value().trim().to_string();
                                studio.save_checker(&apply_name, current_backend, Some(&typed), cx);
                            })),
                    ),
            )
    }

    fn backend_model_picker(
        &self,
        scope: &'static str,
        backend: AgentBackend,
        agents: &AgentSettings,
        target_agent: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut presets = div().h_flex().gap_1().flex_wrap();
        match backend {
            AgentBackend::Claude => {
                for model in Model::CHOICES {
                    let selected = agents.model == model;
                    let val = model.as_str().to_string();
                    let btn = Button::new(SharedString::from(format!("f-{scope}-cm-{val}")))
                        .small()
                        .label(model.label());
                    let btn = if selected { btn.primary() } else { btn };
                    presets = presets.child(btn.on_click(cx.listener(
                        move |studio, _, window, cx| {
                            studio
                                .status_bar
                                .model_input
                                .update(cx, |s, cx| s.set_value(val.clone(), window, cx));
                            studio.apply_backend_model(
                                backend,
                                &val,
                                target_agent,
                                cx,
                            );
                        },
                    )));
                }
            }
            AgentBackend::Codex => {
                let current = agents.codex_model.as_deref().unwrap_or("");
                for (id, label) in CODEX_MODELS {
                    let selected = current == id;
                    let btn = Button::new(SharedString::from(format!("f-{scope}-xm-{label}")))
                        .small()
                        .label(label);
                    let btn = if selected { btn.primary() } else { btn };
                    presets = presets.child(btn.on_click(cx.listener(
                        move |studio, _, window, cx| {
                            studio
                                .status_bar
                                .model_input
                                .update(cx, |s, cx| s.set_value(id, window, cx));
                            studio.apply_backend_model(backend, id, target_agent, cx);
                        },
                    )));
                }
            }
            AgentBackend::Agy => {
                let current = agents.agy_model.as_deref().unwrap_or("");
                for (id, label) in AGY_MODELS {
                    let selected = current == id;
                    let btn = Button::new(SharedString::from(format!("f-{scope}-am-{label}")))
                        .small()
                        .label(label);
                    let btn = if selected { btn.primary() } else { btn };
                    presets = presets.child(btn.on_click(cx.listener(
                        move |studio, _, window, cx| {
                            studio
                                .status_bar
                                .model_input
                                .update(cx, |s, cx| s.set_value(id, window, cx));
                            studio.apply_backend_model(backend, id, target_agent, cx);
                        },
                    )));
                }
            }
        }
        div()
            .v_flex()
            .gap_2()
            .child(presets)
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.status_bar.model_input)))
                    .child(
                        Button::new(SharedString::from(format!("f-{scope}-apply")))
                            .small()
                            .primary()
                            .label("Apply")
                            .on_click(cx.listener(move |studio, _, _, cx| {
                                let typed =
                                    studio.status_bar.model_input.read(cx).value().trim().to_string();
                                studio.apply_backend_model(backend, &typed, target_agent, cx);
                            })),
                    ),
            )
    }

    fn apply_work_backend(
        &mut self,
        backend: AgentBackend,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_work_settings(|s| s.runs_on = backend, cx);
        if let Some(card) = self.workspace.selection.card.clone() {
            self.workspace.set_substep_backend(&card, backend);
        }
        self.status_bar.invalidate();
        self.refresh_status_bar();
        let next_model = self.current_menu_model(FooterMenu::Work);
        self.status_bar
            .model_input
            .update(cx, |s, cx| s.set_value(next_model, window, cx));
        cx.notify();
    }

    fn apply_backend_model(
        &mut self,
        backend: AgentBackend,
        value: &str,
        target_agent: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let trimmed = value.trim().to_string();
        let optional = (!trimmed.is_empty()).then_some(trimmed.clone());
        self.save_work_settings(
            |s| match backend {
                AgentBackend::Claude => s.model = Model::parse(&trimmed),
                AgentBackend::Codex => s.codex_model = optional.clone(),
                AgentBackend::Agy => s.agy_model = optional.clone(),
            },
            cx,
        );
        let live_target = target_agent
            .map(str::to_string)
            .or_else(|| self.workspace.selection.card.clone());
        if let Some(card) = live_target
            && self
                .workspace
                .agents
                .live
                .get(&card)
                .is_some_and(|live| live.backend() == backend)
        {
            let cmd = match backend {
                AgentBackend::Claude => AgentCommand::SwitchModel(Model::parse(&trimmed)),
                AgentBackend::Codex | AgentBackend::Agy => AgentCommand::SwitchBackendModel(optional),
            };
            self.workspace.command(&card, cmd);
        }
        cx.notify();
    }

    fn save_work_settings(
        &mut self,
        edit: impl FnOnce(&mut AgentSettings),
        cx: &mut Context<Self>,
    ) {
        let mut shared = settings::load(&self.workspace.root).unwrap_or_default();
        edit(&mut shared);
        if let Err(err) = settings::save_agents(&self.workspace.root, &shared) {
            self.workspace.error = Some(err.to_string());
        } else {
            self.status_bar.invalidate();
            self.refresh_status_bar();
        }
        cx.notify();
    }

    fn set_checks_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Err(err) = settings::save_checks_enabled(&self.workspace.root, enabled) {
            self.workspace.error = Some(err.to_string());
        } else {
            self.status_bar.invalidate();
            self.refresh_status_bar();
        }
        cx.notify();
    }

    fn save_checker(
        &mut self,
        name: &str,
        backend: CheckerBackend,
        model: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let path = rlab_core::project::layout::config_path(&self.workspace.root);
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = match with_primary_checker(&existing, name, backend, model) {
            Ok(text) => text,
            Err(err) => {
                self.workspace.error = Some(err);
                cx.notify();
                return;
            }
        };
        if let Err(err) = rlab_core::util::fs::write_atomic(&path, updated) {
            self.workspace.error = Some(err.to_string());
        } else {
            self.status_bar.invalidate();
            self.refresh_status_bar();
        }
        cx.notify();
    }
}
