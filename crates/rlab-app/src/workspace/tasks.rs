//! Background work on every tick: agent output, finished runs and checks, freeing and
//! filling session slots, and starting workflow substeps as they become ready.

use rlab_core::checker::verdict::CheckRecord;
use rlab_core::types::Status;

use super::Workspace;
use crate::agents::live::ChatItem;
use crate::agents::{AgentCommand, AgentContext};
use crate::monitor::Monitor;

/// Failed checks the agent is sent back to fix on its own before the researcher decides.
const MAX_AUTO_ROUNDS: u32 = 3;

impl Workspace {
    /// Collect agent output, finished runs and checks. Returns whether anything changed
    /// that the window should show.
    pub fn tick(&mut self) -> bool {
        if !self.has_project() {
            return false;
        }
        // A change the lead asked for holds unstarted and queued substeps before the queue
        // is drained below.
        self.pick_up_revision_planner();
        let monitor = self
            .monitor
            .get_or_insert_with(|| Monitor::start(self.root.clone(), self.waker.clone()));
        let finished = monitor.drain();
        let reviewed = monitor.take_finished_reviews();
        let mut changed = !finished.is_empty() || !reviewed.is_empty();
        for (card, run, code) in finished {
            self.agents.run_finished(&card, &run, code);
        }
        for card in reviewed {
            match rlab_core::checker::plan_review::latest(&self.root, &card) {
                Ok(Some(review)) => self.agents.plan_review_finished(&card, &review),
                Ok(None) => {}
                Err(err) => self.error = Some(format!("Cannot read {card}'s plan review: {err}")),
            }
        }
        changed |= self.pump_agents();
        let records = self.checks.finished();
        changed |= !records.is_empty();
        for (card, why) in self.checks.take_failures() {
            changed = true;
            let what = format!("The independent check could not run: {why}");
            if let Err(err) = rlab_core::project::decisions::event(&self.root, Some(&card), &what) {
                self.error = Some(format!("Cannot record why {card}'s check failed: {err}"));
            }
        }
        for (card, record) in records {
            self.tell_agent(&card, &record);
            if record.passed {
                self.commits.check_passed(&card);
            }
        }
        if changed {
            self.reload();
        }
        changed |= self.wake_when_prerequisites_pass();
        self.nudge_idle_agents();
        changed |= self.free_slots();
        self.run_checks();
        // Again, for a change that only appeared with this tick's reload.
        self.pick_up_revision_planner();
        self.start_ready_workflow_tasks();
        self.rerun_out_of_date();
        // A substep stopped on purpose (by the researcher or the lead) is held: it is no
        // longer offered for resuming after a restart.
        let stopped: Vec<String> = (self.interrupted.pending.iter())
            .filter(|card| self.agents.held.contains(card))
            .cloned()
            .collect();
        self.interrupted.settle(&stopped);
        let working = self.agents.working_cards();
        if let Err(err) = self.interrupted.track(&self.root, working) {
            self.error = Some(format!("Cannot record what is working: {err}"));
        }
        self.refresh_eta(changed);
        changed |= self.run_commits();
        changed
    }

    fn pump_agents(&mut self) -> bool {
        let ctx = AgentContext {
            root: &self.root,
            project: self.project.as_ref(),
            waker: &self.waker,
        };
        let (changed, error) = self.agents.pump(&ctx);
        let error = self.agents.drain_queue(&ctx).or(error);
        if let Some(error) = error {
            self.error = Some(error);
        }
        changed
    }

    /// Give the slots of agents whose cards went to review or finished to queued work.
    fn free_slots(&mut self) -> bool {
        let Some(project) = &self.project else {
            return false;
        };
        // An agent waiting on a run or a plan review gives its slot up; it is queued again
        // when the wait ends.
        let mut runs_going = self.cards_with_runs_going();
        runs_going.extend(self.cards_with_plan_reviews());
        runs_going.extend(self.waiting_on_prerequisites.iter().cloned());
        if self.agents.release_inactive_slots(project, &runs_going) == 0 {
            return false;
        }
        let ctx = AgentContext {
            root: &self.root,
            project: self.project.as_ref(),
            waker: &self.waker,
        };
        if let Some(error) = self.agents.drain_queue(&ctx) {
            self.error = Some(error);
        }
        true
    }

    fn run_checks(&mut self) {
        let waiting = self
            .project
            .iter()
            .flat_map(|project| &project.cards)
            .filter(|card| card.meta.status == Status::Check)
            .map(|card| card.meta.id.clone())
            .collect::<Vec<_>>();
        if !waiting.is_empty() && !self.checks_enabled() {
            for card in &waiting {
                self.skip_check(card, "checks are turned off for this project");
            }
        } else {
            self.checks.auto_start(&self.root, &waiting, &self.waker);
        }
    }

    /// Start agents for ready substeps that never had a session. The sessions file is
    /// only read for substeps not already known to have one, not on every tick.
    /// Substeps being worked on whose prerequisites have not all passed: a revision can
    /// make a started substep wait on another one.
    fn at_work_waiting(&self) -> std::collections::HashSet<String> {
        let (Some(project), Some(workflow)) = (&self.project, &self.workflow) else {
            return Default::default();
        };
        workflow
            .tasks
            .iter()
            .filter(|(substep, task)| {
                project.card(task).is_some_and(super::nudge::at_work)
                    && !workflow.waiting_on(project, substep).is_empty()
            })
            .map(|(_, task)| task.clone())
            .collect()
    }

    /// Wake the agents of substeps whose prerequisites passed since the last tick.
    fn wake_when_prerequisites_pass(&mut self) -> bool {
        let now = self.at_work_waiting();
        let passed: Vec<String> = self
            .waiting_on_prerequisites
            .difference(&now)
            .cloned()
            .collect();
        for card in &passed {
            self.agents.prerequisites_passed(card);
        }
        self.waiting_on_prerequisites = now;
        !passed.is_empty()
    }

    pub(super) fn start_ready_workflow_tasks(&mut self) {
        let mut candidates = self.ready_without_agent();
        candidates.retain(|card| !self.saved_sessions.contains(card));
        if candidates.is_empty() {
            return;
        }
        let saved = match rlab_core::agent::registry::load(&self.root) {
            Ok(saved) => saved,
            Err(err) => {
                self.error = Some(format!("Cannot read the saved agent sessions: {err}"));
                return;
            }
        };
        let has_session = |card: &str| {
            saved.contains_key(card)
                || saved.contains_key(&rlab_core::agent::registry::codex_key(card))
                || saved.contains_key(&rlab_core::agent::registry::agy_key(card))
        };
        let (resumable, fresh): (Vec<String>, Vec<String>) =
            candidates.into_iter().partition(|card| has_session(card));
        self.saved_sessions.extend(resumable);
        let ctx = AgentContext {
            root: &self.root,
            project: self.project.as_ref(),
            waker: &self.waker,
        };
        let mut error = None;
        for card_id in fresh {
            error = self.agents.request_start(&ctx, &card_id).or(error);
        }
        if let Some(error) = error {
            self.error = Some(error);
        }
    }

    /// Ready substeps whose cards are unfinished and have no live, queued or
    /// interrupted agent.
    fn ready_without_agent(&self) -> Vec<String> {
        let (Some(project), Some(workflow)) = (&self.project, &self.workflow) else {
            return Vec::new();
        };
        let completed = workflow.completed(project);
        workflow
            .ready_substeps(&completed)
            .filter_map(|step| workflow.task_of(&step.id))
            .filter(|card_id| {
                project.card(card_id).is_some_and(|card| {
                    matches!(card.meta.status, Status::Plan | Status::Implement)
                }) && !self.agents.live.contains_key(*card_id)
                    && !self.agents.is_queued(card_id)
                    && !self.interrupted.pending.iter().any(|p| p == card_id)
                    && !self.agents.held.contains(card_id)
            })
            .map(str::to_string)
            .collect()
    }

    /// Tell a card's agent how its independent check went.
    fn tell_agent(&mut self, card_id: &str, record: &CheckRecord) {
        let report = format!(".rlab/checks/{card_id}/{:03}.md", record.number);
        if record.passed {
            if let Some(live) = self.agents.live.get_mut(card_id) {
                let text = format!("Checker passed the card ({report}). It is done.");
                live.notice(&text, false);
                live.release_slot();
            }
            return;
        }
        if record.number > MAX_AUTO_ROUNDS {
            if let Some(live) = self.agents.live.get_mut(card_id) {
                let text = format!("Checker failed the card ({report}). Decide how to proceed.");
                live.notice(&text, true);
            }
            return;
        }
        let step = match rlab_core::project::Project::load(&self.root) {
            Ok(project) => project.card(card_id).map(|card| card.meta.step.clone()),
            Err(err) => {
                self.error = Some(format!("Cannot send {card_id} its check findings: {err}"));
                return;
            }
        };
        let Some(step) = step else {
            self.error = Some(format!(
                "Cannot send {card_id} its check findings: no such card"
            ));
            return;
        };
        let prompt = rlab_core::agent::harness_policy::remediation_prompt(card_id, &step, record);
        let shown = format!("Checker failed the card ({report}); Assay sent the findings.");
        if let Some(live) = self.agents.live.get_mut(card_id)
            && live.running()
        {
            let item = ChatItem::Notice {
                text: shown,
                error: true,
            };
            live.send_when_free(prompt, item);
        } else {
            let command = AgentCommand::StartAutomatic {
                message: prompt,
                shown,
            };
            self.command(card_id, command);
        }
    }
}
