//! Keeping the workflow's ETA current: recomputed on the tick every half minute, or at
//! once when files changed, never while a frame is drawn (it reads every trace).

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::Workspace;
use crate::eta::{Eta, workflow_eta};

const REFRESH: Duration = Duration::from_secs(30);

/// The last computed ETA, or why it could not be computed.
#[derive(Default)]
pub struct EtaState {
    pub eta: Option<Eta>,
    pub error: Option<String>,
    computed_at: Option<Instant>,
}

impl Workspace {
    pub(super) fn refresh_eta(&mut self, files_changed: bool) {
        let fresh = self
            .eta
            .computed_at
            .is_some_and(|at| at.elapsed() < REFRESH);
        if fresh && !files_changed {
            return;
        }
        self.eta.computed_at = Some(Instant::now());
        match self.compute_eta() {
            Ok(eta) => {
                self.eta.eta = eta;
                self.eta.error = None;
            }
            Err(err) => self.eta.error = Some(err),
        }
    }

    fn compute_eta(&self) -> Result<Option<Eta>, String> {
        let (Some(manifest), Some(project)) = (&self.workflow, &self.project) else {
            return Ok(None);
        };
        let slots = rlab_core::project::settings::load(&self.root)
            .map_err(|err| format!("Cannot read the session limit: {err}"))?
            .max_sessions;
        let statuses = crate::graph::substep_statuses(
            manifest,
            project,
            &self.agents,
            &self.cards_with_runs_going(),
            &self.cards_with_plan_reviews(),
        );
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|err| format!("The system clock is before 1970: {err}"))?
            .as_millis();
        let now_ms = u64::try_from(now_ms).map_err(|err| err.to_string())?;
        workflow_eta(manifest, project, &statuses, slots, now_ms)
            .map_err(|err| format!("Cannot read the substeps' traces: {err}"))
    }
}
