//! Changing the approved workflow (`rlab_core::project::plan::revision`), on the
//! workspace's side: holding the substeps a change may touch while it is drafted and
//! reviewed, starting the revision planner, bringing agents up to date once the change is
//! approved, and rerunning out-of-date substeps once the work they build on has passed.
//!
//! As with plans, the file steps take the project lock; a frontend whose workspace thread
//! must never wait runs them elsewhere and then calls only the workspace step here.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rlab_core::project::decisions::Author;
use rlab_core::project::plan::revision::{self, AppliedRevision};
use rlab_core::project::plan::{self, WorkflowManifest};
use rlab_core::types::Status;
use rlab_core::util::fs;

use super::Workspace;
use crate::agents::AgentCommand;
use crate::agents::live::LiveSession;

/// Substeps put on hold for the revision being drafted, so that discarding or approving
/// it releases exactly those and never one the researcher stopped themselves.
fn holds_path(root: &Path) -> PathBuf {
    rlab_core::project::layout::state_dir(root).join("revision-held.json")
}

fn revision_holds(root: &Path) -> rlab_core::Result<BTreeSet<String>> {
    Ok(fs::read_json(&holds_path(root))?.unwrap_or_default())
}

impl Workspace {
    /// Ask for a change to the approved workflow, for callers that can wait for the lock.
    pub fn request_revision(&mut self, request: &str) -> bool {
        match revision::start_revision(&self.root, request, Author::Researcher) {
            Ok(planner) => {
                self.revision_started(&planner.meta.id);
                true
            }
            Err(err) => {
                self.error = Some(err.to_string());
                false
            }
        }
    }

    /// After `revision::start_revision`: hold what the change may touch, show the
    /// planner and start its agent.
    pub fn revision_started(&mut self, planner_id: &str) {
        self.revisions_started.insert(planner_id.to_string());
        self.reload();
        if let Err(err) = self.hold_for_revision() {
            self.error = Some(format!(
                "Cannot hold the substeps the change may touch: {err}"
            ));
        }
        self.select_card(planner_id);
        self.command(planner_id, AgentCommand::Start);
    }

    /// On the tick: a revision the lead asked for is written by its own process, so the
    /// studio starts that planner the first time it sees it.
    pub(super) fn pick_up_revision_planner(&mut self) {
        let Some(project) = &self.project else {
            return;
        };
        let Some(planner) = plan::active_planner(project) else {
            return;
        };
        let id = planner.meta.id.clone();
        let new = revision::is_revision_planner(planner)
            && !self.revisions_started.contains(&id)
            && !self.worked_on.contains(&id)
            && !self.agents.live.contains_key(&id)
            && !self.agents.is_queued(&id)
            && !self.agents.held.contains(&id);
        if new {
            self.revision_started(&id);
        }
    }

    /// Every workflow substep that is not finished and has no running agent is held: rlab
    /// does not start it by itself while the change is drafted and reviewed. Running
    /// agents keep going; the review names the ones the change would make obsolete.
    fn hold_for_revision(&mut self) -> rlab_core::Result<()> {
        let (Some(project), Some(workflow)) = (&self.project, &self.workflow) else {
            return Ok(());
        };
        let mut placed = revision_holds(&self.root)?;
        let candidates: Vec<String> = workflow
            .tasks
            .values()
            .filter(|task| {
                project.card(task).is_some_and(|card| {
                    !matches!(card.meta.status, Status::Done | Status::Abandoned)
                })
            })
            .filter(|task| {
                !self
                    .agents
                    .live
                    .get(*task)
                    .is_some_and(LiveSession::running)
            })
            .filter(|task| !self.agents.held.contains(task))
            .cloned()
            .collect();
        for task in candidates {
            self.agents.queue.retain(|queued| *queued != task);
            self.agents.held.hold(&self.root, &task)?;
            placed.insert(task);
        }
        fs::write_json(&holds_path(&self.root), &placed)
    }

    /// Release the holds placed for the revision, once it is approved or discarded.
    pub fn release_revision_holds(&mut self) {
        let placed = match revision_holds(&self.root) {
            Ok(placed) => placed,
            Err(err) => {
                self.error = Some(format!("Cannot read which substeps the change held: {err}"));
                return;
            }
        };
        for task in &placed {
            if let Some(error) = self.agents.release_hold(&self.root, task) {
                self.error = Some(error);
            }
        }
        if let Err(err) = fs::remove_if_present(&holds_path(&self.root)) {
            self.error = Some(format!(
                "Cannot record that the change released its holds: {err}"
            ));
        }
    }

    /// After `revision::approve_revision`: the planner's session ends, agents of substeps
    /// taken out stop, holds are released, redone substeps get their note, and ready
    /// substeps start.
    pub fn revision_approved(&mut self, planner_id: &str, applied: &AppliedRevision) {
        self.agents.discard(planner_id);
        for task in &applied.retired {
            if let Err(err) = self.agents.held.hold(&self.root, task) {
                self.error = Some(format!("Cannot record that {task} is stopped: {err}"));
            }
            self.agents.discard(task);
        }
        self.release_revision_holds();
        self.reload();
        for (task, note) in &applied.redo_now {
            let message = redo_message(&applied.manifest, note);
            let running = self.agents.live.get(task).is_some_and(LiveSession::running);
            let command = if running {
                AgentCommand::Send(message)
            } else {
                AgentCommand::StartWith(message)
            };
            self.command(task, command);
        }
        if let Some((task, _)) = applied.redo_now.first() {
            self.select_card(task);
        }
        self.start_ready_workflow_tasks();
    }

    /// On the tick: out-of-date substeps whose prerequisites have all passed go back to
    /// work, and their agents are told what changed. Held substeps wait for an explicit
    /// start, and nothing reruns while a change is being drafted.
    pub(super) fn rerun_out_of_date(&mut self) {
        let due = self.out_of_date_and_ready();
        if due.is_empty() {
            return;
        }
        let mut rerun = Vec::new();
        let mut problem = None;
        for (task, why) in due {
            match rlab_core::workflow::rerun_out_of_date(&self.root, &task, &why) {
                Ok(_) => rerun.push((task, why)),
                Err(err) => problem = Some(format!("Cannot send {task} back to work: {err}")),
            }
        }
        self.reload();
        let revision = self
            .workflow
            .as_ref()
            .map_or(1, |workflow| workflow.revision);
        for (task, why) in rerun {
            let command = AgentCommand::StartAutomatic {
                message: rerun_message(revision, &why),
                shown: "rlab sent this substep back to work after a change to the workflow."
                    .to_string(),
            };
            self.command(&task, command);
        }
        if problem.is_some() {
            self.error = problem;
        }
    }

    /// Out-of-date tasks that are not held and whose prerequisites passed, with why.
    fn out_of_date_and_ready(&self) -> Vec<(String, String)> {
        let (Some(project), Some(workflow)) = (&self.project, &self.workflow) else {
            return Vec::new();
        };
        if plan::active_planner(project).is_some_and(revision::is_revision_planner) {
            return Vec::new();
        }
        let completed = workflow.completed(project);
        workflow
            .ready_substeps(&completed)
            .filter_map(|substep| {
                let task = workflow.task_of(&substep.id)?;
                let stale = project
                    .card(task)
                    .is_some_and(|card| card.meta.status == Status::Stale);
                if !stale || self.agents.held.contains(task) {
                    return None;
                }
                let why = workflow.changes.get(&substep.id).map_or_else(
                    || "work it builds on changed".to_string(),
                    |change| change.note.clone(),
                );
                Some((task.to_string(), why))
            })
            .collect()
    }
}

/// What a redone substep's agent is told.
fn redo_message(manifest: &WorkflowManifest, note: &str) -> String {
    format!(
        "The researcher approved a change to the workflow (revision {}). This substep is \
         redone. What to change:\n\n{}\n\nMake the change on step `work`, then call \
         complete_step again: the independent checker reviews the work again.",
        manifest.revision,
        note.trim()
    )
}

/// What an out-of-date substep's agent is told when it reruns.
fn rerun_message(revision: u32, why: &str) -> String {
    format!(
        "A change to the workflow (revision {revision}) made this substep out of date: {}. \
         The work it builds on has now passed its check again. Compare your results with \
         its new outputs, update what changed, and call complete_step again: the \
         independent checker reviews the work again.",
        why.trim().trim_end_matches('.')
    )
}
