//! What the footer and the workflow list say an agent runs on: the backend and model a
//! session reported, else the configured choice (with any usage-limit fallback), plus
//! pending switches. Everything here reads the cached settings, never files.

use rlab_app::agents::LEAD_ID;
use rlab_app::agents::live::LiveSession;
use rlab_core::types::AgentBackend;

use crate::Studio;

impl Studio {
    /// The backend and model of `target` (or the selected card), for footer buttons.
    pub(crate) fn agent_badge(&self, target: Option<&str>) -> (AgentBackend, String) {
        let agent = target.or(self.workspace.selection.card.as_deref());
        let live = agent
            .and_then(|id| self.workspace.agents.live.get(id))
            .filter(|live| live.running());
        if let Some(live) = live {
            return (live.backend(), self.live_model(live));
        }
        let backend = agent.map_or_else(|| self.project_backend(), |id| self.backend_to_start(id));
        (
            backend,
            self.configured_model(backend, agent.unwrap_or_default()),
        )
    }

    /// With nothing selected: how many running agents are on each backend, in a fixed
    /// order ("3 on Claude · 1 on Codex"), or `None` when none runs.
    pub(crate) fn work_summary(&self) -> Option<String> {
        let running: Vec<AgentBackend> = self
            .workspace
            .agents
            .live
            .iter()
            .filter(|(id, live)| id.as_str() != LEAD_ID && live.running())
            .map(|(_, live)| live.backend())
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

    /// The backend `card_id`'s next start uses: its setting, moved by a fallback.
    pub(crate) fn backend_to_start(&self, card_id: &str) -> AgentBackend {
        let configured = self.status_bar.backend_for(card_id);
        self.workspace.agents.backend_to_start(configured)
    }

    fn project_backend(&self) -> AgentBackend {
        let configured = self
            .status_bar
            .agents
            .as_ref()
            .map_or(AgentBackend::default(), |agents| agents.runs_on);
        self.workspace.agents.backend_to_start(configured)
    }

    /// The backend an agent is on, for a badge in the workflow list when it differs
    /// from the project default.
    pub(crate) fn backend_badge(&self, card_id: &str) -> Option<&'static str> {
        let backend = self
            .workspace
            .agents
            .live
            .get(card_id)
            .filter(|live| live.running())
            .map_or_else(|| self.backend_to_start(card_id), LiveSession::backend);
        let default = self
            .status_bar
            .agents
            .as_ref()
            .map_or(AgentBackend::default(), |agents| agents.runs_on);
        (backend != default).then(|| backend.label())
    }

    fn live_model(&self, live: &LiveSession) -> String {
        if let Some(requested) = &live.requested_model {
            let shown = if requested.is_empty() {
                "default model"
            } else {
                requested.as_str()
            };
            return format!("{shown} (switching…)");
        }
        live.running_model
            .clone()
            .unwrap_or_else(|| self.configured_model(live.backend(), &live.card_id))
    }

    /// The model configured for `agent_id` on `backend`.
    pub(crate) fn configured_model(&self, backend: AgentBackend, agent_id: &str) -> String {
        let Some(agents) = &self.status_bar.agents else {
            return "default model".to_string();
        };
        let configured = |model: Option<String>| {
            model
                .filter(|model| !model.trim().is_empty())
                .map(|model| format!("{model} (configured)"))
        };
        match backend {
            AgentBackend::Claude => {
                format!(
                    "{} (configured)",
                    agents.claude_model_for(agent_id).as_str()
                )
            }
            AgentBackend::Codex => configured(agents.codex_model_for(agent_id))
                .unwrap_or_else(|| "account default".to_string()),
            AgentBackend::Agy => configured(agents.agy_model_for(agent_id))
                .or_else(|| self.status_bar.agy_default.clone())
                .unwrap_or_else(|| "default".to_string()),
        }
    }
}
