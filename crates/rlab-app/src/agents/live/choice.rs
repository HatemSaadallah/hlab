//! How a new session runs (backend, model, effort, permissions, billing) and the
//! handoff message an agent gets when its conversation moves between backends.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rlab_core::project::settings::{AgentPrefs, AgentSettings};
use rlab_core::project::trace::TraceEvent;
use rlab_core::skills::SkillHomes;
use rlab_core::types::{AgentBackend, Billing, Effort, Model, PermissionMode};
use serde_json::Value;

/// The programs a session runs for each backend, and where they keep the skills the
/// researcher installed (tests point both at stand-ins).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentBinaries {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub agy: PathBuf,
    pub skill_homes: SkillHomes,
}

impl Default for AgentBinaries {
    fn default() -> Self {
        AgentBinaries {
            claude: PathBuf::from("claude"),
            codex: PathBuf::from("codex"),
            agy: PathBuf::from("agy"),
            skill_homes: SkillHomes::from_env(),
        }
    }
}

/// How a new session runs: backend, model, effort, permissions and billing.
pub struct SessionChoice {
    pub agent_backend: AgentBackend,
    pub codex_model: Option<String>,
    pub agy_model: Option<String>,
    pub model: Model,
    pub effort: Effort,
    pub permission_mode: PermissionMode,
    pub backend: Billing,
    pub mcp_servers: BTreeMap<String, Value>,
    pub binaries: AgentBinaries,
}

impl SessionChoice {
    /// From the project's shared `[agents]` settings, the personal API key command, the
    /// target card/substep id, and a model chosen in the panel, if any.
    pub fn from_settings(
        shared: &AgentSettings,
        personal: &AgentPrefs,
        card_id: &str,
        model_override: Option<Model>,
    ) -> SessionChoice {
        let backend = if shared.use_api_key && !personal.api_key_command.is_empty() {
            Billing::Api {
                key_command: personal.api_key_command.clone(),
            }
        } else {
            Billing::Subscription
        };
        SessionChoice {
            agent_backend: shared.backend_for(card_id),
            codex_model: shared.codex_model_for(card_id),
            agy_model: shared.agy_model_for(card_id),
            model: model_override
                .filter(|model| *model != Model::Default)
                .unwrap_or_else(|| shared.claude_model_for(card_id)),
            effort: shared.effort,
            permission_mode: shared.permission_mode,
            backend,
            mcp_servers: personal.mcp_servers.clone(),
            binaries: AgentBinaries::default(),
        }
    }
}

/// Why a conversation moves to another backend, for the handoff and the decision log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchReason {
    /// The backend it ran on reached its usage limit.
    UsageLimit,
    /// The researcher chose another backend for it.
    Researcher,
    /// It last ran on another backend and now starts on its configured one.
    Configured,
    /// The usage limit that moved it away has reset, or the researcher ended the fallback.
    FallbackOver,
}

impl SwitchReason {
    pub fn limit_reached(&self) -> bool {
        *self == SwitchReason::UsageLimit
    }

    /// The "because …" of the decision-log entry.
    pub fn why(&self, from: AgentBackend) -> String {
        match self {
            SwitchReason::UsageLimit => format!("{} reached its usage limit", from.label()),
            SwitchReason::Researcher => "the researcher chose it".to_string(),
            SwitchReason::Configured => {
                format!("its configured backend is no longer {}", from.label())
            }
            SwitchReason::FallbackOver => {
                "the usage limit it was moved away from is over".to_string()
            }
        }
    }
}

/// A concise handoff prompt sent when a session switches from one agent backend to another.
pub fn handoff_message(
    from: AgentBackend,
    card_id: &str,
    step: Option<&str>,
    limit_reached: bool,
) -> String {
    handoff_message_with_trace(from, card_id, step, limit_reached, &[])
}

pub fn handoff_message_with_trace(
    from: AgentBackend,
    card_id: &str,
    step: Option<&str>,
    limit_reached: bool,
    trace: &[TraceEvent],
) -> String {
    rlab_core::agent::harness_policy::handoff_prompt(from, card_id, step, limit_reached, trace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rlab_core::project::settings::LeadModels;

    #[test]
    fn session_choice_honours_project_backend_and_substep_override() {
        let mut shared = AgentSettings {
            runs_on: AgentBackend::Claude,
            codex_model: Some("gpt-6.1-sol".into()),
            ..Default::default()
        };
        shared
            .substeps
            .insert("e0002-train".into(), AgentBackend::Codex);
        let personal = AgentPrefs::default();

        let default_choice = SessionChoice::from_settings(&shared, &personal, "e0001-data", None);
        assert_eq!(default_choice.agent_backend, AgentBackend::Claude);
        let override_choice = SessionChoice::from_settings(&shared, &personal, "e0002-train", None);
        assert_eq!(override_choice.agent_backend, AgentBackend::Codex);
        assert_eq!(override_choice.codex_model.as_deref(), Some("gpt-6.1-sol"));
    }

    #[test]
    fn the_lead_starts_with_its_own_model() {
        let shared = AgentSettings {
            model: Model::Sonnet,
            lead: LeadModels {
                model: Some(Model::Opus),
                ..LeadModels::default()
            },
            ..Default::default()
        };
        let personal = AgentPrefs::default();
        let lead = SessionChoice::from_settings(&shared, &personal, crate::agents::LEAD_ID, None);
        let work = SessionChoice::from_settings(&shared, &personal, "e0001-data", None);
        assert_eq!(lead.model, Model::Opus);
        assert_eq!(work.model, Model::Sonnet);
    }

    #[test]
    fn handoff_message_names_previous_backend_and_current_step() {
        let msg = handoff_message(AgentBackend::Claude, "e0001-data", Some("implement"), true);
        assert!(msg.contains("Claude"));
        assert!(msg.contains("usage limit"));
        assert!(msg.contains("e0001-data"));
        assert!(msg.contains("implement"));
    }
}
