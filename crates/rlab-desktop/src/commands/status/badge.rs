//! Which backend and model an agent runs on, as the footer says it: what a running
//! session reported, else the configured choice (moved by any usage-limit fallback).

use rlab_core::agent::LEAD_ID;
use rlab_core::project::settings::AgentSettings;
use rlab_core::types::{AgentBackend, Model, PermissionMode};
use serde::Serialize;

use super::cache::SettingsSnapshot;
use super::choices::BackendChoice;
use super::facts::{AgentFacts, WorkspaceFacts};

/// Where the model shown comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ModelOrigin {
    /// The running session reported it.
    Running,
    /// Asked for, not yet confirmed by the session.
    Switching,
    /// From the settings; the agent is not running.
    Configured,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentBadge {
    pub backend: BackendChoice,
    pub backend_label: String,
    pub model: String,
    pub origin: ModelOrigin,
}

/// What a badge says in place of a model the settings would name.
const UNREADABLE: &str = "settings unreadable";

/// The backend and model of `agent` (a card id), or of the project when `None`.
pub fn agent_badge(
    facts: &WorkspaceFacts,
    snapshot: &SettingsSnapshot,
    agent: Option<&str>,
) -> AgentBadge {
    if let Some(live) = agent.and_then(|id| facts.running(id)) {
        let (model, origin) = live_model(live, snapshot);
        return badge(live.backend, model, origin);
    }
    if snapshot.agents.is_none() {
        // The settings say which backend and model; with them unreadable, Assay does not know.
        let backend = backend_to_start(facts, snapshot, agent);
        return AgentBadge {
            backend_label: "Unknown".to_string(),
            model: UNREADABLE.to_string(),
            ..badge(backend, String::new(), ModelOrigin::Configured)
        };
    }
    let backend = backend_to_start(facts, snapshot, agent);
    let model = configured_model(snapshot, backend, agent.unwrap_or_default());
    badge(backend, model, ModelOrigin::Configured)
}

fn badge(backend: AgentBackend, model: String, origin: ModelOrigin) -> AgentBadge {
    AgentBadge {
        backend: backend.into(),
        backend_label: backend.label().to_string(),
        model,
        origin,
    }
}

/// The backend `agent`'s next start uses (the project default when `None`): its
/// setting, moved by a fallback.
pub fn backend_to_start(
    facts: &WorkspaceFacts,
    snapshot: &SettingsSnapshot,
    agent: Option<&str>,
) -> AgentBackend {
    let configured = configured_backend(snapshot, agent);
    match facts.fallback {
        Some(fallback) => fallback.apply(configured),
        None => configured,
    }
}

/// The backend the settings choose for `agent`, or the project default when `None`.
pub fn configured_backend(snapshot: &SettingsSnapshot, agent: Option<&str>) -> AgentBackend {
    snapshot
        .agents
        .as_ref()
        .map_or(AgentBackend::default(), |agents| match agent {
            Some(id) => agents.backend_for(id),
            None => agents.runs_on,
        })
}

fn live_model(live: &AgentFacts, snapshot: &SettingsSnapshot) -> (String, ModelOrigin) {
    if let Some(requested) = &live.requested_model {
        let shown = if requested.is_empty() {
            "default model".to_string()
        } else {
            requested.clone()
        };
        return (shown, ModelOrigin::Switching);
    }
    match &live.running_model {
        Some(model) => (model.clone(), ModelOrigin::Running),
        None => (
            configured_model(snapshot, live.backend, &live.card_id),
            ModelOrigin::Configured,
        ),
    }
}

/// The model configured for `agent_id` on `backend`, in words.
pub fn configured_model(
    snapshot: &SettingsSnapshot,
    backend: AgentBackend,
    agent_id: &str,
) -> String {
    let Some(agents) = &snapshot.agents else {
        return UNREADABLE.to_string();
    };
    let named = |model: Option<String>| model.filter(|model| !model.trim().is_empty());
    match backend {
        AgentBackend::Claude => match agents.claude_model_for(agent_id) {
            Model::Default => "default model".to_string(),
            model => model.as_str().to_string(),
        },
        AgentBackend::Codex => {
            named(agents.codex_model_for(agent_id)).unwrap_or_else(|| "account default".to_string())
        }
        AgentBackend::Agy => named(agents.agy_model_for(agent_id))
            .or_else(|| snapshot.agy_default.clone())
            .unwrap_or_else(|| "default model".to_string()),
    }
}

/// With nothing selected: how many running substep agents are on each backend, in a
/// fixed order ("3 on Claude · 1 on Codex"), or `None` when none runs.
pub fn work_summary(facts: &WorkspaceFacts) -> Option<String> {
    let running: Vec<AgentBackend> = facts
        .agents
        .iter()
        .filter(|agent| agent.card_id != LEAD_ID && agent.running)
        .map(|agent| agent.backend)
        .collect();
    let parts: Vec<String> = AgentBackend::ALL
        .into_iter()
        .filter_map(|backend| {
            let count = running.iter().filter(|b| **b == backend).count();
            (count > 0).then(|| format!("{count} on {}", backend.label()))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Effort (Claude and Codex), permissions and billing, for the Work chip's detail.
pub fn work_detail(agents: &AgentSettings, backend: AgentBackend) -> String {
    let permissions = match agents.permission_mode {
        PermissionMode::BypassPermissions => "skips all prompts".to_string(),
        mode => mode.label().to_lowercase(),
    };
    let effort = format!("effort {}", agents.effort.label().to_lowercase());
    match backend {
        AgentBackend::Codex => format!("{effort} · {permissions} · ChatGPT sign-in"),
        AgentBackend::Agy => format!("{permissions} · Antigravity sign-in"),
        AgentBackend::Claude => {
            let billing = if agents.use_api_key {
                "API key"
            } else {
                "subscription"
            };
            format!("{effort} · {permissions} · {billing}")
        }
    }
}

#[cfg(test)]
mod tests {
    use rlab_app::agents::backends::Fallback;
    use rlab_core::project::settings::LeadModels;

    use super::*;

    fn snapshot(agents: AgentSettings) -> SettingsSnapshot {
        SettingsSnapshot {
            agents: Some(agents),
            ..SettingsSnapshot::default()
        }
    }

    fn live(card_id: &str, backend: AgentBackend) -> AgentFacts {
        AgentFacts {
            card_id: card_id.to_string(),
            running: true,
            backend,
            requested_model: None,
            running_model: Some("gpt-6.1-sol".into()),
            pending_switch: None,
            working: false,
        }
    }

    #[test]
    fn with_unreadable_settings_a_stopped_agent_shows_no_made_up_model() {
        let unreadable = SettingsSnapshot::default();
        let badge = agent_badge(&WorkspaceFacts::default(), &unreadable, Some(LEAD_ID));
        assert_eq!(badge.backend_label, "Unknown");
        assert_eq!(badge.model, "settings unreadable");
        let facts = WorkspaceFacts {
            agents: vec![live("r1", AgentBackend::Codex)],
            ..WorkspaceFacts::default()
        };
        let running = agent_badge(&facts, &unreadable, Some("r1"));
        assert_eq!(running.model, "gpt-6.1-sol");
    }

    #[test]
    fn a_running_session_shows_the_model_it_reported() {
        let facts = WorkspaceFacts {
            agents: vec![live("r1", AgentBackend::Codex)],
            ..WorkspaceFacts::default()
        };
        let badge = agent_badge(&facts, &snapshot(AgentSettings::default()), Some("r1"));
        assert_eq!(badge.backend, BackendChoice::Codex);
        assert_eq!(badge.model, "gpt-6.1-sol");
        assert_eq!(badge.origin, ModelOrigin::Running);
    }

    #[test]
    fn a_requested_model_shows_as_switching() {
        let mut agent = live("r1", AgentBackend::Claude);
        agent.requested_model = Some(String::new());
        let facts = WorkspaceFacts {
            agents: vec![agent],
            ..WorkspaceFacts::default()
        };
        let badge = agent_badge(&facts, &snapshot(AgentSettings::default()), Some("r1"));
        assert_eq!(
            (badge.model.as_str(), badge.origin),
            ("default model", ModelOrigin::Switching)
        );
    }

    #[test]
    fn a_stopped_agent_shows_its_configured_choice_moved_by_a_fallback() {
        let agents = AgentSettings {
            model: Model::Opus,
            ..AgentSettings::default()
        };
        let facts = WorkspaceFacts {
            fallback: Some(Fallback {
                from: AgentBackend::Claude,
                to: AgentBackend::Codex,
                until: 0,
            }),
            ..WorkspaceFacts::default()
        };
        let badge = agent_badge(&facts, &snapshot(agents), Some("r2"));
        assert_eq!(badge.backend, BackendChoice::Codex);
        assert_eq!(badge.model, "account default");
        assert_eq!(badge.origin, ModelOrigin::Configured);
    }

    #[test]
    fn the_lead_uses_its_own_model_when_it_has_one() {
        let agents = AgentSettings {
            model: Model::Sonnet,
            lead: LeadModels {
                model: Some(Model::Opus),
                ..LeadModels::default()
            },
            ..AgentSettings::default()
        };
        let settings = snapshot(agents);
        assert_eq!(
            configured_model(&settings, AgentBackend::Claude, LEAD_ID),
            "opus"
        );
        assert_eq!(
            configured_model(&settings, AgentBackend::Claude, "r1"),
            "sonnet"
        );
    }

    #[test]
    fn agy_falls_back_to_its_own_default_model() {
        let mut settings = snapshot(AgentSettings::default());
        settings.agy_default = Some("gemini-4-neon-high".into());
        assert_eq!(
            configured_model(&settings, AgentBackend::Agy, "r1"),
            "gemini-4-neon-high"
        );
    }

    #[test]
    fn running_substeps_are_counted_per_backend_without_the_lead() {
        let mut stopped = live("r4", AgentBackend::Agy);
        stopped.running = false;
        let facts = WorkspaceFacts {
            agents: vec![
                live("r1", AgentBackend::Codex),
                live("r2", AgentBackend::Claude),
                live("r3", AgentBackend::Claude),
                live(LEAD_ID, AgentBackend::Codex),
                stopped,
            ],
            ..WorkspaceFacts::default()
        };
        assert_eq!(
            work_summary(&facts).as_deref(),
            Some("2 on Claude · 1 on Codex")
        );
        assert_eq!(work_summary(&WorkspaceFacts::default()), None);
    }

    #[test]
    fn the_work_detail_names_effort_permissions_and_billing() {
        let agents = AgentSettings {
            use_api_key: true,
            permission_mode: PermissionMode::BypassPermissions,
            ..AgentSettings::default()
        };
        assert_eq!(
            work_detail(&agents, AgentBackend::Claude),
            "effort default · skips all prompts · API key"
        );
        assert_eq!(
            work_detail(&agents, AgentBackend::Agy),
            "skips all prompts · Antigravity sign-in"
        );
    }
}
