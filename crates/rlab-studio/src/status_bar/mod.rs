//! The clickable status bar along the bottom: which backend and model do the work,
//! which runs the lead and which checks the work, a usage-limit fallback, plus usage.
//! Clicking Work, Lead or Checker opens a compact popover right above the footer.
//!
//! Settings and backend defaults are read on the studio's tick and after saves, and
//! cached here: drawing a frame never touches the disk.

mod badge;
mod checker;
mod eta;

use std::time::{Duration, Instant};

use gpui_kit::component::button::*;
use gpui_kit::component::input::InputState;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rlab_app::agents::LEAD_ID;
use rlab_core::checker::config::{ProjectChecks, effective_agy_model};
use rlab_core::project::settings::{self, AgentSettings};
use rlab_core::types::{AgentBackend, CheckerBackend, Effort, PermissionMode};

pub use checker::CheckerSummary;

use crate::Studio;

const REFRESH: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FooterMenu {
    Work,
    Lead,
    Checker,
    Eta,
}

/// The configured choices the bar shows until sessions report what they really run, plus
/// which quick-edit popover (if any) is open.
pub struct StatusBar {
    pub(crate) agents: Option<AgentSettings>,
    pub(crate) checks: Option<ProjectChecks>,
    /// Why the project settings could not be read, shown in the footer.
    pub(crate) settings_error: Option<String>,
    pub(crate) checker: CheckerSummary,
    /// AGY's own default model, from its settings file.
    agy_default: Option<String>,
    read_at: Option<Instant>,
    pub(crate) open: Option<FooterMenu>,
    pub(crate) model_input: Entity<InputState>,
}

impl StatusBar {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        Self {
            agents: None,
            checks: None,
            settings_error: None,
            checker: CheckerSummary::default(),
            agy_default: None,
            read_at: None,
            open: None,
            model_input: cx.new(|cx| {
                InputState::new(window, cx).placeholder("Custom model ID (blank = default)")
            }),
        }
    }

    /// Read again on the next tick (after saving settings or changing a backend).
    pub fn invalidate(&mut self) {
        self.read_at = None;
    }

    /// Configured backend for `card_id` from the cached project settings.
    pub fn backend_for(&self, card_id: &str) -> AgentBackend {
        self.agents
            .as_ref()
            .map_or(AgentBackend::default(), |agents| {
                agents.backend_for(card_id)
            })
    }
}

impl Studio {
    /// Re-read the settings the footer shows, at most every few seconds unless
    /// invalidated. Called from the tick and after saves, never while drawing.
    pub(crate) fn refresh_status_bar(&mut self) {
        let stale = self
            .status_bar
            .read_at
            .is_none_or(|at| at.elapsed() > REFRESH);
        if !stale {
            return;
        }
        let root = &self.workspace.root;
        let agents = settings::load(root);
        let checks = ProjectChecks::load(root);
        let bar = &mut self.status_bar;
        bar.settings_error = match (&agents, &checks) {
            (Err(err), _) | (_, Err(err)) => Some(err.to_string()),
            _ => None,
        };
        bar.agents = agents.ok();
        bar.checks = checks.ok();
        bar.checker = CheckerSummary::read(bar.checks.as_ref());
        bar.agy_default = effective_agy_model();
        bar.read_at = Some(Instant::now());
    }

    /// Refresh now, e.g. right after the researcher changed a setting.
    pub(crate) fn reload_status_bar(&mut self) {
        self.status_bar.invalidate();
        self.refresh_status_bar();
    }

    pub fn status_bar(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (sidebar, border, muted_fg) = (theme.sidebar, theme.border, theme.muted_foreground);
        div()
            .h_flex()
            .gap_2()
            .items_center()
            .px_2()
            .py_1()
            .text_xs()
            .bg(sidebar)
            .flex_wrap()
            .border_t_1()
            .border_color(border)
            .children(self.eta_chip(cx))
            .children(self.fallback_chip(cx))
            .children(self.settings_error_chip(cx))
            .child(self.work_button(cx))
            .child(self.lead_button(cx))
            .child(self.checker_button(cx))
            .child(div().flex_1())
            .children(
                self.usage_summary()
                    .map(|usage| div().pr_1().text_color(muted_fg).child(usage)),
            )
    }

    fn backend_color(&self, backend: AgentBackend, cx: &App) -> Hsla {
        let theme = cx.theme();
        match backend {
            AgentBackend::Claude => theme.primary,
            AgentBackend::Codex => theme.info,
            AgentBackend::Agy => theme.success,
        }
    }

    fn work_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (backend, model) = self.agent_badge(None);
        let summary = self
            .workspace
            .selection
            .card
            .is_none()
            .then(|| self.work_summary())
            .flatten();
        let value = summary.unwrap_or_else(|| format!("{} · {model}", backend.label()));
        let detail = self.work_detail(backend);
        let color = self.backend_color(backend, cx);
        self.footer_button(
            "footer-work",
            FooterMenu::Work,
            "Work",
            value,
            detail,
            color,
            cx,
        )
    }

    fn lead_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (backend, model) = self.agent_badge(Some(LEAD_ID));
        let value = format!("{} · {model}", backend.label());
        let color = self.backend_color(backend, cx);
        self.footer_button(
            "footer-lead",
            FooterMenu::Lead,
            "Lead",
            value,
            None,
            color,
            cx,
        )
    }

    fn checker_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let color = match self.status_bar.checker.backend {
            Some(CheckerBackend::Claude) => theme.primary,
            Some(CheckerBackend::Agy) => theme.success,
            Some(CheckerBackend::Codex | CheckerBackend::Command) | None => theme.info,
        };
        let summary = &self.status_bar.checker;
        let value = match &summary.warning {
            Some(_) => format!("{} ⚠", summary.label),
            None => summary.label.clone(),
        };
        let menu = FooterMenu::Checker;
        self.footer_button("footer-checker", menu, "Checker", value, None, color, cx)
    }

    /// Effort (Claude and Codex), permissions and billing for the Work button.
    fn work_detail(&self, backend: AgentBackend) -> Option<String> {
        let agents = self.status_bar.agents.as_ref()?;
        let permissions = match agents.permission_mode {
            PermissionMode::BypassPermissions => "skip all prompts",
            mode => mode.label(),
        }
        .to_lowercase();
        let effort = match agents.effort {
            Effort::Default => "default",
            effort => effort.as_str(),
        };
        Some(match backend {
            AgentBackend::Codex => format!("effort {effort} · {permissions} · ChatGPT sign-in"),
            AgentBackend::Agy => format!("{permissions} · Antigravity"),
            AgentBackend::Claude => {
                let billing = if agents.use_api_key {
                    "API key"
                } else {
                    "subscription"
                };
                format!("effort {effort} · {permissions} · {billing}")
            }
        })
    }

    /// "Running on Codex until Claude resets at 14:05", with a way back.
    fn fallback_chip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let fallback = self.workspace.agents.active_fallback()?;
        let warning = cx.theme().warning;
        let back = Button::new("footer-end-fallback")
            .ghost()
            .xsmall()
            .label(format!("Back to {}", fallback.from.label()))
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.workspace.end_fallback();
                cx.notify();
            }));
        Some(
            div()
                .h_flex()
                .gap_1()
                .items_center()
                .px_2()
                .rounded_md()
                .bg(warning.opacity(0.15))
                .child(fallback.describe())
                .child(back),
        )
    }

    fn settings_error_chip(&self, cx: &App) -> Option<Div> {
        let error = self.status_bar.settings_error.as_ref()?;
        Some(
            div()
                .text_color(cx.theme().danger)
                .child(format!("Settings unreadable: {error}")),
        )
    }

    fn usage_summary(&self) -> Option<String> {
        let usage = self
            .workspace
            .agents
            .live
            .values()
            .find_map(|live| live.usage)?;
        let percent =
            |value: Option<f64>| value.map_or("–".to_string(), |v| format!("{:.0}%", v * 100.0));
        Some(format!(
            "5-hour {} · 7-day {}",
            percent(usage.five_hour),
            percent(usage.seven_day)
        ))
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
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let (muted_fg, muted_bg) = (theme.muted_foreground, theme.muted);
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
