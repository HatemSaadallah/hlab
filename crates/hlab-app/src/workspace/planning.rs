//! Planning a workflow, approving or discarding the plan, and abandoning a workflow.
//!
//! Each action has two parts: a file step in `hlab_core::project::plan`, which takes the
//! project lock and may wait for it, and a workspace step here that brings agents and
//! the selection up to date. The methods that do both are for callers that can wait; a
//! frontend whose workspace thread must never wait runs the file step elsewhere and then
//! calls only the workspace step.

use hlab_core::project::plan::{self, WorkflowManifest};

use super::{Selection, Workspace};
use crate::agents::AgentCommand;

impl Workspace {
    pub fn create_plan(&mut self, prompt: &str) -> bool {
        match plan::start_planning(&self.root, prompt) {
            Ok(card) => {
                self.planning_started(&card.meta.id);
                true
            }
            Err(err) => {
                self.error = Some(err.to_string());
                false
            }
        }
    }

    /// After `plan::start_planning`: show the new planner and start its agent.
    pub fn planning_started(&mut self, planner_id: &str) {
        self.reload();
        self.select_card(planner_id);
        self.command(planner_id, AgentCommand::Start);
    }

    /// Approve the plan revision the researcher reviewed. The planner's agent is only
    /// stopped once approval has succeeded, so a refused approval loses nothing.
    pub fn approve_plan(&mut self, planner_id: &str, reviewed_revision: &str) {
        match plan::approve(&self.root, planner_id, reviewed_revision) {
            Ok(workflow) => self.plan_approved(planner_id, &workflow),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// After `plan::approve`: the planner's session ends, the first ready substep is
    /// selected and the ready substeps start.
    pub fn plan_approved(&mut self, planner_id: &str, workflow: &WorkflowManifest) {
        self.agents.discard(planner_id);
        self.reload();
        let completed = std::collections::HashSet::new();
        let first_task = workflow
            .ready_substeps(&completed)
            .next()
            .and_then(|step| workflow.task_of(&step.id))
            .map(str::to_string);
        if let Some(task_id) = first_task {
            self.select_card(&task_id);
        }
        self.start_ready_workflow_tasks();
    }

    /// Throw away the plan being drafted, so a new prompt can be planned.
    pub fn discard_plan(&mut self, planner_id: &str) {
        self.agents.discard(planner_id);
        match plan::discard_planner(&self.root, planner_id) {
            Ok(()) => self.plan_discarded(),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// After `plan::discard_planner` (with the planner's session already discarded).
    pub fn plan_discarded(&mut self) {
        self.release_revision_holds();
        self.selection = Selection::default();
        self.reload();
    }

    /// Stop the running workflow; substeps that have not passed are marked abandoned.
    pub fn abandon_workflow(&mut self) {
        self.discard_workflow_agents();
        match plan::abandon_workflow(&self.root) {
            Ok(_) => self.reload(),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// End the session of every workflow task, before `plan::abandon_workflow`.
    pub fn discard_workflow_agents(&mut self) {
        let tasks: Vec<String> = self
            .workflow
            .iter()
            .flat_map(|workflow| workflow.tasks.values().cloned())
            .collect();
        for task in &tasks {
            // Held first: the cards are written as abandoned later, off this thread, and
            // until then the tick must not start their agents again.
            if let Err(err) = self.agents.held.hold(&self.root, task) {
                self.error = Some(format!("Cannot record that {task} is stopped: {err}"));
            }
            self.agents.discard(task);
        }
    }

    /// Whether the loaded workflow still has substeps that have not settled.
    pub fn workflow_running(&self) -> bool {
        match (&self.workflow, &self.project) {
            (Some(workflow), Some(project)) => !workflow.is_finished(project),
            _ => false,
        }
    }
}
