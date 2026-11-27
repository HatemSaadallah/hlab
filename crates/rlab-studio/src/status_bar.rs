//! The status bar along the bottom: which backend and model do the work, which runs the
//! lead and which checks the work, plus usage. Settings are re-read every few seconds, not
//! on every frame.

use std::time::{Duration, Instant};

use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::LEAD_ID;
use rlab_core::checker::config::{ProjectChecks, effective_model};
use rlab_core::project::settings::{self, AgentSettings};
use rlab_core::types::{AgentBackend, CheckerBackend, Effort, PermissionMode};

use crate::Studio;

const REFRESH: Duration = Duration::from_secs(5);

/// The configured choices the bar shows until sessions report what they really run.
#[derive(Default)]
pub struct StatusBar {
    agents: Option<AgentSettings>,
    checker: Option<String>,
    read_at: Option<Instant>,
}

impl StatusBar {
    /// Force a refresh on the next frame (after saving settings or changing a substep backend).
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

fn checker_label(root: &std::path::Path) -> String {
    let Ok(checks) = ProjectChecks::load(root) else {
        return "unreadable checker settings".to_string();
    };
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
    if checker.backend == CheckerBackend::Codex {
        label.push_str(" · ChatGPT sign-in");
    }
    label
}

impl Studio {
    fn refresh_status_bar(&mut self) {
        let stale = self
            .status_bar
            .read_at
            .is_none_or(|at| at.elapsed() > REFRESH);
        if !stale {
            return;
        }
        self.status_bar.agents = settings::load(&self.workspace.root).ok();
        self.status_bar.checker = Some(checker_label(&self.workspace.root));
        self.status_bar.read_at = Some(Instant::now());
    }

    /// The backend and model a running session reported, or the configured choice.
    fn agent_badge(&self, target: Option<&str>) -> (AgentBackend, String) {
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
            None => self
                .workspace
                .selection
                .card
                .as_deref()
                .map_or_else(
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
            AgentBackend::Claude => self
                .status_bar
                .agents
                .as_ref()
                .map_or_else(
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
        }
    }

    pub fn status_bar(&mut self, cx: &mut Context<Self>) -> Div {
        self.refresh_status_bar();
        let theme = cx.theme();
        let (accent, info, muted) = (theme.primary, theme.info, theme.muted_foreground);
        let dot_color = |backend: AgentBackend| match backend {
            AgentBackend::Claude => accent,
            AgentBackend::Codex => info,
        };
        let item = |label: &'static str, value: String, detail: Option<String>, color: Hsla| {
            div()
                .h_flex()
                .gap_1p5()
                .items_center()
                .child(div().size(px(7.)).rounded_full().bg(color))
                .child(div().text_color(muted).child(label))
                .child(div().child(value))
                .children(detail.map(|detail| div().text_color(muted).child(detail)))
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
        div()
            .h_flex()
            .gap_4()
            .items_center()
            .px_3()
            .py_1()
            .text_xs()
            .bg(theme.sidebar)
            .border_t_1()
            .border_color(theme.border)
            .child(item(
                "Work",
                format!("{} · {work_model}", work_backend.label()),
                work_detail,
                dot_color(work_backend),
            ))
            .child(item(
                "Lead",
                format!("{} · {lead_model}", lead_backend.label()),
                None,
                dot_color(lead_backend),
            ))
            .child(item(
                "Checker",
                self.status_bar.checker.clone().unwrap_or_default(),
                None,
                info,
            ))
            .child(div().flex_1())
            .children(usage.map(|usage| div().text_color(muted).child(usage)))
    }
}
