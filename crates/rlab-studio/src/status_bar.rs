//! The clickable status bar along the bottom: which backend and model do the work,
//! which runs the lead and which checks the work, plus usage. Clicking Work, Lead or
//! Checker opens a compact popover right above the footer to switch backends, models,
//! effort, permissions or checks immediately.

use std::time::{Duration, Instant};

use gpui_kit::component::input::InputState;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rlab_app::agents::LEAD_ID;
use rlab_core::checker::config::{ProjectChecks, effective_agy_model, effective_model};
use rlab_core::project::settings::{self, AgentSettings};
use rlab_core::types::{AgentBackend, CheckerBackend, Effort, PermissionMode};

use crate::Studio;

const REFRESH: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FooterMenu {
    Work,
    Lead,
    Checker,
}

/// The configured choices the bar shows until sessions report what they really run, plus
/// which quick-edit popover (if any) is open.
pub struct StatusBar {
    pub(crate) agents: Option<AgentSettings>,
    pub(crate) checks: Option<ProjectChecks>,
    checker: Option<String>,
    read_at: Option<Instant>,
    pub(crate) open: Option<FooterMenu>,
    pub(crate) model_input: Entity<InputState>,
}

impl StatusBar {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        Self {
            agents: None,
            checks: None,
            checker: None,
            read_at: None,
            open: None,
            model_input: cx
                .new(|cx| InputState::new(window, cx).placeholder("Custom model ID (blank = default)")),
        }
    }

    /// Force a refresh on the next frame (after saving settings or changing a backend).
    pub fn invalidate(&mut self) {
        self.read_at = None;
    }

    /// Configured backend for `card_id` from the cached project settings.
    pub fn backend_for(&self, card_id: &str) -> AgentBackend {
        self.agents
            .as_ref()
            .map_or(AgentBackend::default(), |agents| agents.backend_for(card_id))
    }
}

fn checker_label(checks: Option<&ProjectChecks>) -> String {
    let Some(checks) = checks else {
        return "unreadable checker settings".to_string();
    };
    if !checks.check.enabled {
        return "Off (skipped)".to_string();
    }
    let name = checks
        .check
        .checkers
        .first()
        .cloned()
        .unwrap_or_else(|| "codex".to_string());
    let Some(checker) = checks.checkers.get(&name) else {
        return format!("{name} (not configured)");
    };
    let backend = match checker.backend {
        CheckerBackend::Codex => "Codex",
        CheckerBackend::Claude => "Claude",
        CheckerBackend::Agy => "AGY",
        CheckerBackend::Command => "Command",
    };
    let (model, effort) = effective_model(checker);
    let mut label = format!(
        "{backend} · {}",
        model.unwrap_or_else(|| "default model".to_string())
    );
    if let Some(effort) = effort {
        label.push_str(&format!(" · reasoning {effort}"));
    }
    match checker.backend {
        CheckerBackend::Codex => label.push_str(" · ChatGPT sign-in"),
        CheckerBackend::Agy => label.push_str(" · Antigravity"),
        _ => {}
    }
    label
}

impl Studio {
    pub(crate) fn refresh_status_bar(&mut self) {
        let stale = self
            .status_bar
            .read_at
            .is_none_or(|at| at.elapsed() > REFRESH);
        if !stale {
            return;
        }
        self.status_bar.agents = settings::load(&self.workspace.root).ok();
        self.status_bar.checks = ProjectChecks::load(&self.workspace.root).ok();
        self.status_bar.checker = Some(checker_label(self.status_bar.checks.as_ref()));
        self.status_bar.read_at = Some(Instant::now());
    }

    /// The backend and model a running session reported, or the configured choice.
    pub(crate) fn agent_badge(&self, target: Option<&str>) -> (AgentBackend, String) {
        let live = match target {
            Some(id) => self
                .workspace
                .agents
                .live
                .get(id)
                .filter(|live| live.running()),
            None => self
                .workspace
                .selection
                .card
                .as_deref()
                .and_then(|id| self.workspace.agents.live.get(id))
                .filter(|live| live.running())
                .or_else(|| {
                    self.workspace
                        .agents
                        .live
                        .iter()
                        .find(|(id, live)| id.as_str() != LEAD_ID && live.running())
                        .map(|(_, live)| live)
                }),
        };
        if let Some(live) = live {
            let backend = live.backend();
            let model = live
                .running_model
                .clone()
                .unwrap_or_else(|| self.configured_model(backend));
            return (backend, model);
        }
        let backend = match target {
            Some(id) => self.status_bar.backend_for(id),
            None => self.workspace.selection.card.as_deref().map_or_else(
                || {
                    self.status_bar
                        .agents
                        .as_ref()
                        .map_or(AgentBackend::Claude, |agents| agents.runs_on)
                },
                |id| self.status_bar.backend_for(id),
            ),
        };
        (backend, self.configured_model(backend))
    }

    fn configured_model(&self, backend: AgentBackend) -> String {
        match backend {
            AgentBackend::Claude => self.status_bar.agents.as_ref().map_or_else(
                || "default model".to_string(),
                |agents| format!("{} (configured)", agents.model.as_str()),
            ),
            AgentBackend::Codex => self
                .status_bar
                .agents
                .as_ref()
                .and_then(|agents| agents.codex_model.as_deref())
                .filter(|model| !model.trim().is_empty())
                .map_or_else(
                    || "account default".to_string(),
                    |model| format!("{model} (configured)"),
                ),
            AgentBackend::Agy => self
                .status_bar
                .agents
                .as_ref()
                .and_then(|agents| agents.agy_model.as_deref())
                .filter(|model| !model.trim().is_empty())
                .map(|model| format!("{model} (configured)"))
                .or_else(effective_agy_model)
                .unwrap_or_else(|| "default".to_string()),
        }
    }

    pub fn status_bar(&mut self, cx: &mut Context<Self>) -> Div {
        self.refresh_status_bar();
        let theme = cx.theme();
        let (accent, info, success, muted_fg, muted_bg, sidebar, border) = (
            theme.primary,
            theme.info,
            theme.success,
            theme.muted_foreground,
            theme.muted,
            theme.sidebar,
            theme.border,
        );
        let dot_color = |backend: AgentBackend| match backend {
            AgentBackend::Claude => accent,
            AgentBackend::Codex => info,
            AgentBackend::Agy => success,
        };
        let (work_backend, work_model) = self.agent_badge(None);
        let (lead_backend, lead_model) = self.agent_badge(Some(LEAD_ID));
        let work_detail = self.status_bar.agents.as_ref().map(|agents| {
            let permissions = match agents.permission_mode {
                PermissionMode::BypassPermissions => "skip all prompts",
                mode => mode.label(),
            };
            match work_backend {
                AgentBackend::Codex => format!("{} · ChatGPT sign-in", permissions.to_lowercase()),
                AgentBackend::Agy => format!("{} · Antigravity", permissions.to_lowercase()),
                AgentBackend::Claude => {
                    let effort = if agents.effort == Effort::Default {
                        "default".to_string()
                    } else {
                        agents.effort.as_str().to_string()
                    };
                    let billing = if agents.use_api_key {
                        "API key"
                    } else {
                        "subscription"
                    };
                    format!(
                        "effort {effort} · {} · {billing}",
                        permissions.to_lowercase()
                    )
                }
            }
        });
        let usage = self
            .workspace
            .agents
            .live
            .values()
            .filter_map(|live| live.usage)
            .next()
            .map(|usage| {
                let percent = |value: Option<f64>| {
                    value.map_or("–".to_string(), |v| format!("{:.0}%", v * 100.0))
                };
                format!(
                    "5-hour {} · 7-day {}",
                    percent(usage.five_hour),
                    percent(usage.seven_day)
                )
            });
        let checker_color = self
            .status_bar
            .checks
            .as_ref()
            .and_then(|c| c.selected().ok())
            .and_then(|list| list.first().map(|(_, cfg)| cfg.backend))
            .map_or(info, |b| match b {
                CheckerBackend::Claude => accent,
                CheckerBackend::Agy => success,
                CheckerBackend::Codex | CheckerBackend::Command => info,
            });
        let work_btn = self.footer_button(
            "footer-work",
            FooterMenu::Work,
            "Work",
            format!("{} · {work_model}", work_backend.label()),
            work_detail,
            dot_color(work_backend),
            muted_fg,
            muted_bg,
            cx,
        );
        let lead_btn = self.footer_button(
            "footer-lead",
            FooterMenu::Lead,
            "Lead",
            format!("{} · {lead_model}", lead_backend.label()),
            None,
            dot_color(lead_backend),
            muted_fg,
            muted_bg,
            cx,
        );
        let checker_btn = self.footer_button(
            "footer-checker",
            FooterMenu::Checker,
            "Checker",
            self.status_bar.checker.clone().unwrap_or_default(),
            None,
            checker_color,
            muted_fg,
            muted_bg,
            cx,
        );
        div()
            .h_flex()
            .gap_2()
            .items_center()
            .px_2()
            .py_1()
            .text_xs()
            .bg(sidebar)
            .border_t_1()
            .border_color(border)
            .child(work_btn)
            .child(lead_btn)
            .child(checker_btn)
            .child(div().flex_1())
            .children(usage.map(|usage| div().pr_1().text_color(muted_fg).child(usage)))
    }

    #[allow(clippy::too_many_arguments)]
    fn footer_button(
        &self,
        id: &'static str,
        menu: FooterMenu,
        label: &'static str,
        value: String,
        detail: Option<String>,
        color: Hsla,
        muted_fg: Hsla,
        muted_bg: Hsla,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.status_bar.open == Some(menu);
        div()
            .id(id)
            .h_flex()
            .gap_1p5()
            .items_center()
            .px_2()
            .py_0p5()
            .rounded_md()
            .cursor_pointer()
            .when(active, |el| el.bg(muted_bg))
            .hover(move |style| style.bg(muted_bg))
            .child(div().size(px(7.)).rounded_full().bg(color))
            .child(div().text_color(muted_fg).child(label))
            .child(div().child(value))
            .children(detail.map(|detail| div().text_color(muted_fg).child(detail)))
            .on_click(cx.listener(move |studio, _, window, cx| {
                studio.toggle_footer_menu(menu, window, cx);
            }))
    }
}
