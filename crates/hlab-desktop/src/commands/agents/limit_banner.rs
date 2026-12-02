//! The usage-limit banner over a conversation: snoozed until the limit resets, or the
//! limit reached with the other backends to carry on with.

use hlab_app::agents::Agents;
use hlab_app::agents::live::LiveSession;
use hlab_core::types::AgentBackend;
use serde::Serialize;

use super::chat_items::{AgentBackendOption, backend_option};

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
    use hlab_app::agents::{AgentCommand, LEAD_ID};
    use hlab_app::workspace::Workspace;
    use hlab_core::agent::{LimitStatus, Usage};

    use super::super::fixture::Fixture;
    use super::*;

    fn limit_of(workspace: &Workspace) -> Option<LimitView> {
        let live = workspace.agents.live.get(LEAD_ID).unwrap();
        limit_view(live, &workspace.agents)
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
        let limit = limit_of(&fx.workspace);
        let Some(LimitView::Reached {
            backend, options, ..
        }) = limit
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
        let limit = limit_of(&fx.workspace);
        let Some(LimitView::Reached { options, .. }) = limit else {
            panic!("the limit banner");
        };
        assert_eq!(options[0].backend.label, "AGY");
        assert_eq!(options[0].at_limit_until, None);
        assert_eq!(options[1].backend.label, "Codex");
        assert_eq!(options[1].at_limit_until, Some(1_900_000_000.0));
    }
}
