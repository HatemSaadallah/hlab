//! Keeping workflow substeps moving without the researcher: an agent that ends its turn
//! before its substep is finished, with nothing to answer and no run to wait for, is told
//! to carry on. It is told at most [`MAX_NUDGES`] times in a row; after that it waits for
//! the researcher, and the activity panel says why.

use rlab_core::project::plan;
use rlab_core::types::Status;

use super::Workspace;
use crate::agents::LEAD_ID;

/// Whether a card is a substep its agent should be working on. Workflow substeps keep the
/// `plan` status while their agent works (only the checker moves them on), and a substep
/// sent back by its check is `implement`; planners are not substeps.
pub fn at_work(card: &rlab_core::project::card::Card) -> bool {
    matches!(card.meta.status, Status::Plan | Status::Implement) && !plan::is_planner(card)
}

/// How many times in a row Assay asks an agent to carry on before leaving it to the
/// researcher: enough to get past a turn that ended early, not enough to spin.
pub const MAX_NUDGES: u32 = 2;

impl Workspace {
    pub(super) fn nudge_idle_agents(&mut self) {
        let ids: Vec<String> = self
            .agents
            .live
            .iter()
            .filter(|(_, live)| live.turn_ended)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            let nudge = self.should_nudge(&id);
            let Some(live) = self.agents.live.get_mut(&id) else {
                continue;
            };
            live.turn_ended = false;
            let Some(step) = nudge else {
                continue;
            };
            live.nudges += 1;
            let message = format!(
                "Your substep is not finished: you are still on step `{step}` and have not \
                 called complete_step. Carry on with it now. If you need a decision only \
                 the researcher can make, ask with ask_user; if you cannot go on, call \
                 report_blocked. If you started a run, Assay tells you when it ends."
            );
            live.send_automatic(
                &message,
                "Its turn ended before the substep was finished; Assay asked it to carry on.",
            );
        }
    }

    /// The step to carry on with, when `id`'s agent stopped early and should be nudged.
    fn should_nudge(&self, id: &str) -> Option<String> {
        if id == LEAD_ID {
            return None;
        }
        let live = self.agents.live.get(id)?;
        let card = self.project.as_ref()?.card(id)?;
        let stopped_early = at_work(card) && live.is_idle() && live.nudges < MAX_NUDGES;
        let waits_on_run = self.monitor.as_ref().is_some_and(|monitor| {
            !monitor.running_runs(id).is_empty() || monitor.reviewing.iter().any(|card| card == id)
        });
        let waits_on_prerequisites = self.waiting_on_prerequisites.contains(id);
        (stopped_early && !waits_on_run && !waits_on_prerequisites).then(|| card.meta.step.clone())
    }
}
