//! The status bar along the bottom of the window: the workflow's ETA, a usage-limit
//! fallback with a way back, unreadable settings, and what does the work, leads the
//! project and checks the work, plus the usage limits a session reported.

use hlab_core::agent::LEAD_ID;
use serde::Serialize;

use super::badge::{AgentBadge, agent_badge, work_detail, work_summary};
use super::cache::SettingsSnapshot;
use super::choices::CheckerBackendChoice;
use super::facts::WorkspaceFacts;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum EtaState {
    /// The ETA could not be worked out.
    Unavailable,
    /// Every substep is done.
    Done,
    /// Work is left; see the minutes and finish time.
    Running,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EtaChip {
    pub state: EtaState,
    pub minutes_left: f64,
    /// Some substeps have no estimate, so the real time is at least this.
    pub at_least: bool,
    /// When the workflow should be done, Unix seconds.
    pub finish_unix: f64,
    /// Waiting on the researcher, or a substep ran past its estimate.
    pub needs_attention: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FallbackChip {
    /// "Running on Codex until Claude resets at 14:05".
    pub text: String,
    /// The backend the button goes back to, e.g. "Claude".
    pub back_to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkChip {
    pub badge: AgentBadge,
    /// With nothing selected: "3 on Claude · 1 on Codex".
    pub running_summary: Option<String>,
    /// "effort high · accept edits · subscription".
    pub detail: Option<String>,
    /// Whose work this is: the selected substep's title, or "all substeps".
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckerChip {
    pub backend: Option<CheckerBackendChoice>,
    /// "Codex · gpt-6.1-sol", "Off".
    pub label: String,
    /// "Codex's own default · ChatGPT sign-in".
    pub detail: Option<String>,
    pub warning: Option<String>,
    /// `None` when the settings could not be read.
    pub enabled: Option<bool>,
}

/// Fractions between 0 and 1 of each Claude usage window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UsageChip {
    pub five_hour: Option<f64>,
    pub seven_day: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StatusBarView {
    pub has_project: bool,
    /// Only while a workflow is approved.
    pub eta: Option<EtaChip>,
    pub fallback: Option<FallbackChip>,
    pub settings_error: Option<String>,
    pub work: WorkChip,
    pub lead: AgentBadge,
    pub checker: CheckerChip,
    pub usage: Option<UsageChip>,
}

pub fn status_bar_view(facts: &WorkspaceFacts, snapshot: &SettingsSnapshot) -> StatusBarView {
    StatusBarView {
        has_project: facts.has_project,
        eta: eta_chip(facts),
        fallback: facts.fallback.map(|fallback| FallbackChip {
            text: fallback.describe(),
            back_to: fallback.from.label().to_string(),
        }),
        settings_error: snapshot.error.clone(),
        work: work_chip(facts, snapshot),
        lead: agent_badge(facts, snapshot, Some(LEAD_ID)),
        checker: CheckerChip {
            backend: snapshot.checker.backend.map(Into::into),
            label: snapshot.checker.label.clone(),
            detail: snapshot.checker.detail.clone(),
            warning: snapshot.checker.warning.clone(),
            enabled: snapshot.checker.enabled,
        },
        usage: facts.usage.map(|usage| UsageChip {
            five_hour: usage.five_hour,
            seven_day: usage.seven_day,
        }),
    }
}

fn work_chip(facts: &WorkspaceFacts, snapshot: &SettingsSnapshot) -> WorkChip {
    // The lead has its own chip; with it selected, this one is about all substeps, as the
    // Work popover is.
    let selected = facts.selected_substep();
    let badge = agent_badge(facts, snapshot, selected.map(|(id, _)| id.as_str()));
    let running_summary = selected.is_none().then(|| work_summary(facts)).flatten();
    let detail = snapshot
        .agents
        .as_ref()
        .map(|agents| work_detail(agents, badge.backend.into()));
    let scope = selected.map_or_else(|| "all substeps".to_string(), |(_, title)| title.clone());
    WorkChip {
        badge,
        running_summary,
        detail,
        scope,
    }
}

fn eta_chip(facts: &WorkspaceFacts) -> Option<EtaChip> {
    if !facts.has_workflow {
        return None;
    }
    let empty = EtaChip {
        state: EtaState::Done,
        minutes_left: 0.0,
        at_least: false,
        finish_unix: 0.0,
        needs_attention: false,
    };
    if facts.eta_error.is_some() {
        return Some(EtaChip {
            state: EtaState::Unavailable,
            ..empty
        });
    }
    let Some(eta) = &facts.eta else {
        return Some(empty);
    };
    Some(EtaChip {
        state: EtaState::Running,
        minutes_left: eta.minutes_left,
        at_least: eta.unknown > 0,
        finish_unix: eta.finish_unix as f64,
        needs_attention: eta.waiting_on_you > 0 || eta.substeps.iter().any(|row| row.overdue),
    })
}

#[cfg(test)]
mod tests {
    use hlab_app::agents::backends::Fallback;
    use hlab_app::eta::{Basis, Eta, SubstepEta};
    use hlab_app::graph::SubstepStatus;
    use hlab_core::types::AgentBackend;

    use super::*;
    use crate::commands::status::facts::AgentFacts;

    fn eta(waiting_on_you: usize, overdue: bool, unknown: usize) -> Eta {
        Eta {
            minutes_left: 200.0,
            finish_unix: 1_795_798_800,
            substeps: vec![SubstepEta {
                substep: "s1".into(),
                title: "Smoke run".into(),
                status: SubstepStatus::Working,
                minutes_left: Some(30.0),
                basis: Some(Basis::Agent),
                note: String::new(),
                overdue,
                finish_unix: None,
            }],
            unknown,
            waiting_on_you,
            plan_scale: 1.0,
        }
    }

    fn with_workflow(eta: Option<Eta>, error: Option<&str>) -> WorkspaceFacts {
        WorkspaceFacts {
            has_workflow: true,
            eta,
            eta_error: error.map(str::to_string),
            ..WorkspaceFacts::default()
        }
    }

    #[test]
    fn there_is_no_eta_without_a_workflow() {
        assert_eq!(eta_chip(&WorkspaceFacts::default()), None);
    }

    #[test]
    fn the_eta_says_done_unavailable_or_how_long() {
        let done = eta_chip(&with_workflow(None, None)).unwrap();
        assert_eq!(done.state, EtaState::Done);
        let broken = eta_chip(&with_workflow(Some(eta(0, false, 0)), Some("bad trace"))).unwrap();
        assert_eq!(broken.state, EtaState::Unavailable);
        let running = eta_chip(&with_workflow(Some(eta(0, false, 2)), None)).unwrap();
        assert_eq!(running.state, EtaState::Running);
        assert!(running.at_least);
        assert!(!running.needs_attention);
    }

    #[test]
    fn the_eta_needs_attention_when_waiting_on_you_or_overdue() {
        let waiting = eta_chip(&with_workflow(Some(eta(1, false, 0)), None)).unwrap();
        assert!(waiting.needs_attention);
        let overdue = eta_chip(&with_workflow(Some(eta(0, true, 0)), None)).unwrap();
        assert!(overdue.needs_attention);
    }

    #[test]
    fn a_fallback_offers_the_way_back_to_its_backend() {
        let facts = WorkspaceFacts {
            fallback: Some(Fallback {
                from: AgentBackend::Claude,
                to: AgentBackend::Codex,
                until: 0,
            }),
            ..WorkspaceFacts::default()
        };
        let snapshot = SettingsSnapshot {
            agents: Some(hlab_core::project::settings::AgentSettings::default()),
            ..SettingsSnapshot::default()
        };
        let view = status_bar_view(&facts, &snapshot);
        let fallback = view.fallback.unwrap();
        assert_eq!(fallback.back_to, "Claude");
        assert!(fallback.text.contains("Codex"), "{}", fallback.text);
        assert_eq!(view.work.badge.backend_label, "Codex");
    }

    #[test]
    fn with_a_substep_selected_the_work_chip_is_about_it() {
        let facts = WorkspaceFacts {
            selected: Some(("r1".into(), "Smoke run".into())),
            ..WorkspaceFacts::default()
        };
        let view = status_bar_view(&facts, &SettingsSnapshot::default());
        assert_eq!(view.work.scope, "Smoke run");
        assert_eq!(view.work.running_summary, None);
    }

    #[test]
    fn with_the_lead_selected_the_work_chip_is_about_all_substeps() {
        let lead_on_codex = AgentFacts {
            card_id: LEAD_ID.to_string(),
            running: true,
            backend: AgentBackend::Codex,
            requested_model: None,
            running_model: Some("gpt-6.1-sol".into()),
            pending_switch: None,
            working: false,
        };
        let facts = WorkspaceFacts {
            selected: Some((LEAD_ID.to_string(), "Project lead".into())),
            agents: vec![lead_on_codex],
            ..WorkspaceFacts::default()
        };
        let snapshot = SettingsSnapshot {
            agents: Some(hlab_core::project::settings::AgentSettings::default()),
            ..SettingsSnapshot::default()
        };
        let view = status_bar_view(&facts, &snapshot);
        assert_eq!(view.work.scope, "all substeps");
        assert_eq!(view.work.badge.backend_label, "Claude");
        assert_eq!(view.lead.backend_label, "Codex");
    }
}
