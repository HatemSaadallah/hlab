//! The status bar along the bottom: which model does the work, which runs the lead and
//! which checks the work, plus usage. Settings are re-read every few seconds, not on
//! every frame.

use std::time::{Duration, Instant};

use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::LEAD_ID;
use rlab_core::checker::config::{ProjectChecks, effective_model};
use rlab_core::project::settings::{self, AgentSettings};
use rlab_core::types::{CheckerBackend, Effort, PermissionMode};

use crate::Studio;

const REFRESH: Duration = Duration::from_secs(5);

/// The configured choices the bar shows until sessions report what they really run.
#[derive(Default)]
pub struct StatusBar {
    agents: Option<AgentSettings>,
    checker: Option<String>,
    read_at: Option<Instant>,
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

    /// The model a running session reported, or the configured choice.
    fn work_model(&self, agent: Option<&str>) -> String {
        let live = self.workspace.agents.live.iter().find(|(id, live)| {
            live.running() && agent.map_or(id.as_str() != LEAD_ID, |agent| id.as_str() == agent)
        });
        if let Some(model) = live.and_then(|(_, live)| live.running_model.clone()) {
            return model;
        }
        let configured = self
            .status_bar
            .agents
            .as_ref()
            .map(|agents| agents.model.as_str().to_string());
        configured.map_or_else(
            || "default model".to_string(),
            |model| format!("{model} (configured)"),
        )
    }

    pub fn status_bar(&mut self, cx: &mut Context<Self>) -> Div {
        self.refresh_status_bar();
        let theme = cx.theme();
        let (accent, info, muted) = (theme.primary, theme.info, theme.muted_foreground);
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
        let work_detail = self.status_bar.agents.as_ref().map(|agents| {
            let effort = if agents.effort == Effort::Default {
                "default".to_string()
            } else {
                agents.effort.as_str().to_string()
            };
            let permissions = match agents.permission_mode {
                PermissionMode::BypassPermissions => "skip all prompts",
                mode => mode.label(),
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
                format!("Claude · {}", self.work_model(None)),
                work_detail,
                accent,
            ))
            .child(item(
                "Lead",
                format!("Claude · {}", self.work_model(Some(LEAD_ID))),
                None,
                accent,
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
