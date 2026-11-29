//! The researcher's backend choices: one substep's backend, or the project default.
//! Each is saved first, logged, and only then applied to live agents.

use rlab_core::project::{decisions, settings};
use rlab_core::types::AgentBackend;

use super::Workspace;
use crate::agents::AgentCommand;

impl Workspace {
    /// Save a per-substep backend override (clearing it when it matches the project
    /// default), log it, and move any live session for `card_id` to `backend`.
    pub fn set_substep_backend(&mut self, card_id: &str, backend: AgentBackend) {
        let Some(current) = self.agent_settings() else {
            return;
        };
        let previous = current.backend_for(card_id);
        let override_value = (backend != current.runs_on).then_some(backend);
        if let Err(err) = settings::save_substep_backend(&self.root, card_id, override_value) {
            self.error = Some(format!("Cannot save the backend: {err}"));
            return;
        }
        if previous != backend {
            let what = format!(
                "Set this agent to run on {} (was {})",
                backend.label(),
                previous.label()
            );
            self.log_choice(Some(card_id), &what);
        }
        self.command(card_id, AgentCommand::SwitchBackend(backend));
    }

    /// Change the project's default backend. Agents without their own choice move to
    /// it when they next start; running agents are not cut off.
    pub fn set_project_backend(&mut self, backend: AgentBackend) {
        let Some(mut current) = self.agent_settings() else {
            return;
        };
        let previous = current.runs_on;
        if previous == backend {
            return;
        }
        current.runs_on = backend;
        if let Err(err) = settings::save_agents(&self.root, &current) {
            self.error = Some(format!("Cannot save the backend: {err}"));
            return;
        }
        let what = format!(
            "Set the project's default backend to {} (was {})",
            backend.label(),
            previous.label()
        );
        self.log_choice(None, &what);
    }

    /// End a "continue with" fallback before the limit resets; agents moved by it go
    /// back to their own backend between turns.
    pub fn end_fallback(&mut self) {
        self.command(crate::agents::LEAD_ID, AgentCommand::EndFallback);
    }

    /// The project's agent settings, or `None` with the error shown: saving over a file
    /// Assay cannot read would wipe the researcher's other settings.
    fn agent_settings(&mut self) -> Option<settings::AgentSettings> {
        match settings::load(&self.root) {
            Ok(current) => Some(current),
            Err(err) => {
                self.error = Some(format!("Cannot read the agent settings: {err}"));
                None
            }
        }
    }

    fn log_choice(&mut self, task: Option<&str>, what: &str) {
        if let Err(err) = decisions::by_researcher(&self.root, task, what) {
            self.error = Some(format!("Could not write the decision log: {err}"));
        }
    }
}
