//! The project chat in the right column: the lead (or the planner while one is
//! selected), its usage and session choices, the usage-limit banner, the conversation,
//! and what its composer offers.

use rlab_app::agents::live::LiveSession;
use rlab_app::agents::{Agents, LEAD_ID};
use rlab_app::workspace::Workspace;
use rlab_core::types::{AgentBackend, Effort, Model};
use serde::{Deserialize, Serialize};

use super::chat_items::{
    AgentBackendOption, ChatEntry, PendingRequest, backend_option, chat_entries,
    chat_entries_from_items, pending_request,
};
use super::status_card::{StatusCard, agent_card};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum EffortId {
    Default,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl From<Effort> for EffortId {
    fn from(effort: Effort) -> Self {
        match effort {
            Effort::Default => EffortId::Default,
            Effort::Low => EffortId::Low,
            Effort::Medium => EffortId::Medium,
            Effort::High => EffortId::High,
            Effort::Xhigh => EffortId::Xhigh,
            Effort::Max => EffortId::Max,
        }
    }
}

impl From<EffortId> for Effort {
    fn from(effort: EffortId) -> Self {
        match effort {
            EffortId::Default => Effort::Default,
            EffortId::Low => Effort::Low,
            EffortId::Medium => Effort::Medium,
            EffortId::High => Effort::High,
            EffortId::Xhigh => Effort::Xhigh,
            EffortId::Max => Effort::Max,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Choice<T> {
    pub id: T,
    pub label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UsageView {
    /// Fractions 0–1 of the 5-hour and 7-day plan limits.
    pub five_hour: Option<f64>,
    pub seven_day: Option<f64>,
    pub resets_at: Option<f64>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum LimitView {
    Snoozed {
        until: f64,
    },
    Reached {
        backend: String,
        resets_at: Option<f64>,
        /// The two other backends, available ones first; the first is suggested.
        options: Vec<LimitOption>,
        /// What "Use …" does to the other agents.
        detail: String,
    },
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ComposerView {
    /// "Send", or "Start planning" for a planner that is not running.
    pub send_label: String,
    pub running: bool,
    pub can_interrupt: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChatPanel {
    /// The card id it talks to, or the lead's.
    pub target: String,
    pub planning: bool,
    pub title: String,
    pub subtitle: Option<String>,
    pub status: StatusCard,
    pub usage: Option<UsageView>,
    /// Claude sessions only.
    pub models: Vec<Choice<String>>,
    /// Not for AGY, which takes no effort setting.
    pub efforts: Vec<Choice<EffortId>>,
    pub limit: Option<LimitView>,
    pub entries: Vec<ChatEntry>,
    pub pending: Option<PendingRequest>,
    pub more_pending: u32,
    /// `None` while it is queued: there is nothing to send to yet.
    pub composer: Option<ComposerView>,
}

pub fn chat_panel(workspace: &Workspace) -> ChatPanel {
    let target = workspace.chat_target();
    let planning = target != LEAD_ID;
    let who = if planning { "The planner" } else { "The lead" };
    let live = workspace.agents.live.get(&target);
    let running = workspace.agent_running(&target);
    let (entries, _) = match live {
        Some(_) => chat_entries(live, None),
        None => workspace
            .project
            .as_ref()
            .and_then(|project| project.trace(&target).ok())
            .map(|trace| {
                let items = LiveSession::replay_items(&trace);
                chat_entries_from_items(&items, None)
            })
            .unwrap_or_default(),
    };
    let (pending, more_pending) = pending_request(live);
    let composer = (!workspace.agents.is_queued(&target)).then(|| ComposerView {
        send_label: if planning && !running {
            "Start planning"
        } else {
            "Send"
        }
        .to_string(),
        running,
        can_interrupt: running && live.is_some_and(|live| live.busy_since.is_some()),
    });
    ChatPanel {
        status: agent_card(&workspace.agents.state(&target), who),
        title: if planning {
            "Workflow planner"
        } else {
            "Project chat"
        }
        .to_string(),
        subtitle: (!planning).then(|| {
            "The lead answers questions about all the work and acts on it for you.".to_string()
        }),
        usage: live.and_then(|live| live.usage).map(|usage| UsageView {
            five_hour: usage.five_hour,
            seven_day: usage.seven_day,
            resets_at: (usage.resets_at > 0).then_some(usage.resets_at as f64),
        }),
        models: live.map_or_else(Vec::new, model_choices),
        efforts: live.map_or_else(Vec::new, effort_choices),
        limit: live.and_then(|live| limit_view(live, &workspace.agents)),
        entries,
        pending,
        more_pending,
        composer,
        target,
        planning,
    }
}

fn model_choices(live: &LiveSession) -> Vec<Choice<String>> {
    if live.backend() != AgentBackend::Claude {
        return Vec::new();
    }
    Model::CHOICES
        .into_iter()
        .map(|model| Choice {
            id: model.as_str().to_string(),
            label: model.label().to_string(),
            selected: model == live.config.model,
        })
        .collect()
}

fn effort_choices(live: &LiveSession) -> Vec<Choice<EffortId>> {
    if live.backend() == AgentBackend::Agy {
        return Vec::new();
    }
    Effort::ALL
        .into_iter()
        .map(|effort| Choice {
            id: effort.into(),
            label: effort.label().to_string(),
            selected: effort == live.config.effort,
        })
        .collect()
}

/// A backend the limited agents could carry on with.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LimitOption {
    #[serde(flatten)]
    pub backend: AgentBackendOption,
    /// Set when this backend is at its usage limit too: when it resets (Unix seconds, 0
    /// when unknown).
    pub at_limit_until: Option<f64>,
}

pub(super) fn limit_view(live: &LiveSession, agents: &Agents) -> Option<LimitView> {
    if let Some(until) = live.snooze_until {
        return Some(LimitView::Snoozed {
            until: until as f64,
        });
    }
    if !live.limit_hit {
        return None;
    }
    let current = live.backend();
    let resets_at = live.usage.map_or(0, |usage| usage.resets_at);
    Some(LimitView::Reached {
        backend: current.label().to_string(),
        resets_at: (resets_at > 0).then_some(resets_at as f64),
        options: limit_options(current, agents),
        detail: handoff_detail(current),
    })
}

/// The other backends, those not at their limit first, so the suggestion never points at
/// a backend that is out of quota too.
fn limit_options(current: AgentBackend, agents: &Agents) -> Vec<LimitOption> {
    let mut options: Vec<LimitOption> = current
        .others()
        .into_iter()
        .map(|backend| LimitOption {
            backend: backend_option(backend),
            at_limit_until: agents.limit_resets_at(backend).map(|until| until as f64),
        })
        .collect();
    options.sort_by_key(|option| option.at_limit_until.is_some());
    options
}

/// What "Use …" does, in the banner.
fn handoff_detail(current: AgentBackend) -> String {
    let [first, second] = current.others();
    format!(
        "This agent and every other agent on {current} that reached the limit carry on \
         with {} or {}, with a handoff. Agents that start before {current} resets follow; \
         afterwards they go back to {current}.",
        first.label(),
        second.label(),
        current = current.label(),
    )
}

#[cfg(test)]
mod tests {
    use rlab_app::agents::AgentCommand;
    use rlab_core::agent::{LimitStatus, Usage};

    use super::super::fixture::{Fixture, ask};
    use super::super::status_card::StatusKind;
    use super::*;

    #[test]
    fn the_lead_waits_to_be_asked_before_it_starts() {
        let fx = Fixture::new(&[("e1", "implement")]);
        let panel = chat_panel(&fx.workspace);
        assert_eq!(panel.target, LEAD_ID);
        assert_eq!(panel.title, "Project chat");
        assert_eq!(panel.status.kind, StatusKind::NotStarted);
        assert!(panel.models.is_empty());
        let composer = panel.composer.unwrap();
        assert_eq!(composer.send_label, "Send");
        assert!(!composer.running);
    }

    #[test]
    fn a_running_claude_lead_offers_models_and_efforts_and_its_question() {
        let mut fx = Fixture::new(&[]);
        fx.workspace.command(LEAD_ID, AgentCommand::Start);
        let live = fx.workspace.agents.live.get_mut(LEAD_ID).unwrap();
        live.pending.push_back(ask("q1", "Which split?"));
        let panel = chat_panel(&fx.workspace);
        assert_eq!(panel.models.len(), Model::CHOICES.len());
        assert!(panel.models.iter().any(|choice| choice.selected));
        assert_eq!(panel.efforts.len(), Effort::ALL.len());
        assert!(matches!(
            panel.pending,
            Some(PendingRequest::Question { .. })
        ));
        assert_eq!(panel.status.kind, StatusKind::NeedsYou);
    }

    #[test]
    fn at_the_usage_limit_the_banner_offers_the_two_other_backends() {
        let mut fx = Fixture::new(&[]);
        fx.workspace.command(LEAD_ID, AgentCommand::Start);
        let live = fx.workspace.agents.live.get_mut(LEAD_ID).unwrap();
        live.limit_hit = true;
        live.usage = Some(Usage {
            status: LimitStatus::Rejected,
            resets_at: 1_900_000_000,
            five_hour: Some(1.0),
            seven_day: Some(0.4),
        });
        let panel = chat_panel(&fx.workspace);
        let Some(LimitView::Reached {
            backend, options, ..
        }) = panel.limit
        else {
            panic!("the limit banner");
        };
        assert_eq!(backend, "Claude");
        let labels: Vec<&str> = options
            .iter()
            .map(|option| option.backend.label.as_str())
            .collect();
        assert_eq!(labels, ["Codex", "AGY"]);
        assert!(options.iter().all(|option| option.at_limit_until.is_none()));
        assert_eq!(panel.usage.unwrap().resets_at, Some(1_900_000_000.0));
    }

    #[test]
    fn a_backend_also_at_its_limit_is_offered_last_with_its_reset_time() {
        let mut fx = Fixture::new(&[]);
        fx.workspace.command(LEAD_ID, AgentCommand::Start);
        // Codex hit its limit earlier, in a session that has ended since.
        fx.workspace
            .agents
            .backends
            .limits
            .insert(AgentBackend::Codex, 1_900_000_000);
        let live = fx.workspace.agents.live.get_mut(LEAD_ID).unwrap();
        live.limit_hit = true;
        let panel = chat_panel(&fx.workspace);
        let Some(LimitView::Reached { options, .. }) = panel.limit else {
            panic!("the limit banner");
        };
        assert_eq!(options[0].backend.label, "AGY");
        assert_eq!(options[0].at_limit_until, None);
        assert_eq!(options[1].backend.label, "Codex");
        assert_eq!(options[1].at_limit_until, Some(1_900_000_000.0));
    }

    #[test]
    fn saved_lead_history_is_shown_before_the_lead_restarts() {
        let fx = Fixture::new(&[]);
        let trace_path = fx.workspace.project.as_ref().unwrap().trace_path(LEAD_ID);
        rlab_core::project::trace::append(
            &trace_path,
            &rlab_core::project::trace::TraceEvent::now(
                LEAD_ID,
                LEAD_ID,
                rlab_core::project::trace::TraceKind::Message {
                    session: "s1".into(),
                    uuid: String::new(),
                    role: rlab_core::project::trace::Role::User,
                    summary: "Switch everything to notebooks".into(),
                    text: Some("Switch everything to notebooks\nincluding training.".into()),
                },
            ),
        )
        .unwrap();
        rlab_core::project::trace::append(
            &trace_path,
            &rlab_core::project::trace::TraceEvent::now(
                LEAD_ID,
                LEAD_ID,
                rlab_core::project::trace::TraceKind::Message {
                    session: "s1".into(),
                    uuid: "m1".into(),
                    role: rlab_core::project::trace::Role::Agent,
                    summary: "Stopped active runs".into(),
                    text: Some("Stopped active runs.\n\nReady for the new plan.".into()),
                },
            ),
        )
        .unwrap();
        let panel = chat_panel(&fx.workspace);
        assert_eq!(panel.status.kind, StatusKind::NotStarted);
        assert_eq!(panel.entries.len(), 2);
        assert!(matches!(
            &panel.entries[0],
            ChatEntry::User { text } if text.contains("including training.")
        ));
        assert!(matches!(
            &panel.entries[1],
            ChatEntry::Agent { text } if text.contains("Ready for the new plan.")
        ));
    }
}
