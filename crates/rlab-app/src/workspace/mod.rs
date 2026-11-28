//! Shared project state and background work for studio frontends.

pub mod activity;
mod backend;
mod commits;
mod eta;
pub mod messaging;
mod nudge;
mod reopen;
mod resume;
pub mod substep_status;
mod tasks;

pub use eta::EtaState;
pub use nudge::{MAX_NUDGES, at_work};
pub use resume::ResumeOutcome;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rlab_core::project::Project;

use rlab_core::project::flow::{self, FlowNode, NodeState};
use rlab_core::project::plan::{self, Draft, WorkflowManifest};
use rlab_core::project::playbook::Playbook;
use rlab_core::project::trace::TraceEvent;

use crate::Waker;
use crate::agents::{AgentCommand, AgentContext, Agents};
use crate::checks::Checks;
use crate::projects::{self, Request};

/// The selected card, with everything needed to draw its flow.
pub struct CardView {
    pub card_id: String,
    pub playbook: Playbook,
    pub trace: Vec<TraceEvent>,
    pub nodes: Vec<FlowNode>,
}

/// Steps done out of total, and the state of the current step, for board rows.
#[derive(Clone, Copy)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub current: NodeState,
}

#[derive(Default)]
pub struct Selection {
    pub card: Option<String>,
    pub step: Option<String>,
    pub event: Option<usize>,
}

pub struct Workspace {
    pub root: PathBuf,
    pub project: Option<Project>,
    pub progress: HashMap<String, Progress>,
    pub view: Option<CardView>,
    pub plan_draft: Option<Draft>,
    pub workflow: Option<WorkflowManifest>,
    pub selection: Selection,
    pub error: Option<String>,
    pub agents: Agents,
    pub checks: Checks,
    pub monitor: Option<crate::monitor::Monitor>,
    /// Work cut off when rlab last closed, offered for resuming.
    pub interrupted: crate::interrupted::Interrupted,
    /// Ready substeps already found to have a saved session, so the sessions file is not
    /// read again for them on every tick.
    saved_sessions: std::collections::HashSet<String>,
    /// The workflow's ETA, kept current on the tick.
    pub eta: EtaState,
    /// Agents with a saved conversation on any backend: they have worked before, so a
    /// stopped one is paused, not "not started". Read on reload, never while drawing.
    pub worked_on: std::collections::HashSet<String>,
    /// When rlab last looked for done substeps that were never committed.
    commits_checked_at: Option<std::time::Instant>,
    waker: Waker,
}

impl Workspace {
    pub fn open(root: &Path, waker: Waker) -> Self {
        let mut workspace = Self {
            root: root.to_owned(),
            project: None,
            progress: HashMap::new(),
            view: None,
            plan_draft: None,
            workflow: None,
            selection: Selection::default(),
            error: None,
            agents: Agents::default(),
            checks: Checks::default(),
            monitor: None,
            interrupted: Default::default(),
            saved_sessions: Default::default(),
            eta: EtaState::default(),
            commits_checked_at: None,
            worked_on: Default::default(),
            waker,
        };
        workspace.reload();
        if workspace.has_project() {
            match crate::interrupted::Interrupted::load(root) {
                Ok(interrupted) => workspace.interrupted = interrupted,
                Err(err) => workspace.error = Some(format!("Cannot read what was working: {err}")),
            }
            match crate::agents::held::Held::load(root) {
                Ok(held) => workspace.agents.held = held,
                Err(err) => {
                    workspace.error = Some(format!("Cannot read which substeps are on hold: {err}"))
                }
            }
            match crate::agents::backends::BackendState::load(root) {
                Ok(backends) => workspace.agents.backends = backends,
                Err(err) => {
                    workspace.error = Some(format!("Cannot read which backends agents use: {err}"));
                }
            }
        }
        workspace
    }

    pub fn reload(&mut self) {
        if !self.has_project() {
            self.project = None;
            self.progress.clear();
            self.selection = Selection::default();
            self.view = None;
            self.plan_draft = None;
            self.workflow = None;
            self.error = None;
            return;
        }
        match Project::load(&self.root) {
            Ok(project) => {
                let (progress, problems) = card_progress(&project);
                self.progress = progress;
                let mut problems = problems;
                match rlab_core::agent::registry::load(&self.root) {
                    Ok(sessions) => self.worked_on = worked_on(&sessions),
                    Err(err) => problems.push(format!("Cannot read saved conversations: {err}")),
                }
                let workflow = match plan::load_manifest(&self.root) {
                    Ok(workflow) => workflow,
                    Err(err) => {
                        problems.push(err.to_string());
                        None
                    }
                };
                self.error = (!problems.is_empty()).then(|| problems.join("\n"));
                let selected = self
                    .selection
                    .card
                    .as_ref()
                    .and_then(|id| project.card(id))
                    .or_else(|| {
                        let workflow = workflow.as_ref()?;
                        let completed = workflow.completed(&project);
                        let step = workflow.ready_substeps(&completed).next()?;
                        project.card(workflow.task_of(&step.id)?)
                    })
                    .or_else(|| {
                        let workflow = workflow.as_ref()?;
                        let (_, step) = workflow.proposal.substeps().next()?;
                        project.card(workflow.task_of(&step.id)?)
                    })
                    .or_else(|| project.cards.first())
                    .map(|card| card.meta.id.clone());
                self.project = Some(project);
                self.workflow = workflow;
                if let Some(id) = selected {
                    self.select_card(&id);
                } else {
                    self.view = None;
                    self.selection = Selection::default();
                }
            }
            Err(err) => {
                self.error = Some(err.to_string());
                self.project = None;
                self.progress.clear();
                self.selection = Selection::default();
                self.view = None;
                self.plan_draft = None;
                self.workflow = None;
            }
        }
    }

    pub fn has_project(&self) -> bool {
        projects::is_project(&self.root)
    }

    pub fn handle(&mut self, request: Request) {
        let root = match request {
            Request::Open(root) => root,
            Request::Create(root) => {
                let global = rlab_core::project::rules::global_dir();
                let created = std::fs::create_dir_all(&root)
                    .map_err(|err| err.to_string())
                    .and_then(|()| {
                        rlab_core::project::scaffold::init(&root, global.as_deref())
                            .map_err(|err| err.to_string())
                    });
                if let Err(err) = created {
                    self.error = Some(err);
                    return;
                }
                root
            }
        };
        let next = Self::open(&root, self.waker.clone());
        if next.project.is_none() || !next.has_project() {
            self.error = next
                .error
                .or_else(|| Some(format!("No research project in {}", root.display())));
            return;
        }
        *self = next;
        if let Err(err) = projects::remember(&root) {
            self.error = Some(err);
        }
    }

    pub fn command(&mut self, card_id: &str, command: AgentCommand) {
        let ctx = AgentContext {
            root: &self.root,
            project: self.project.as_ref(),
            waker: &self.waker,
        };
        if let Some(error) = self.agents.apply(&ctx, card_id, command) {
            self.error = Some(error);
        }
    }

    pub fn create_plan(&mut self, prompt: &str) -> bool {
        match plan::start_planning(&self.root, prompt) {
            Ok(card) => {
                self.reload();
                self.select_card(&card.meta.id);
                self.command(&card.meta.id, AgentCommand::Start);
                true
            }
            Err(err) => {
                self.error = Some(err.to_string());
                false
            }
        }
    }

    /// Approve the plan revision the researcher reviewed. The planner's agent is only
    /// stopped once approval has succeeded, so a refused approval loses nothing.
    pub fn approve_plan(&mut self, planner_id: &str, reviewed_revision: &str) {
        match plan::approve(&self.root, planner_id, reviewed_revision) {
            Ok(workflow) => {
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
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// Throw away the plan being drafted, so a new prompt can be planned.
    pub fn discard_plan(&mut self, planner_id: &str) {
        self.agents.discard(planner_id);
        match plan::discard_planner(&self.root, planner_id) {
            Ok(()) => {
                self.selection = Selection::default();
                self.reload();
            }
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// Stop the running workflow; substeps that have not passed are marked abandoned.
    pub fn abandon_workflow(&mut self) {
        let tasks: Vec<String> = self
            .workflow
            .iter()
            .flat_map(|workflow| workflow.tasks.values().cloned())
            .collect();
        for task in &tasks {
            self.agents.discard(task);
        }
        match plan::abandon_workflow(&self.root) {
            Ok(_) => self.reload(),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    pub fn start_check(&mut self, card_id: &str) {
        self.checks.start(&self.root, card_id, &self.waker);
    }

    pub fn select_card(&mut self, card_id: &str) {
        let changed = self.selection.card.as_deref() != Some(card_id);
        self.selection.card = Some(card_id.to_string());
        if changed {
            self.selection.step = None;
            self.selection.event = None;
        }
        self.view = None;
        self.plan_draft = None;
        let Some(project) = &self.project else {
            return;
        };
        match build_view(project, card_id) {
            Ok(view) => {
                self.selection.event = self
                    .selection
                    .event
                    .filter(|index| *index < view.trace.len());
                self.selection.step = self
                    .selection
                    .step
                    .take()
                    .filter(|step| view.nodes.iter().any(|node| &node.step_id == step));
                self.view = Some(view);
            }
            Err(err) => self.error = Some(err.to_string()),
        }
        match plan::load_draft(&self.root, card_id) {
            Ok(draft) => self.plan_draft = draft,
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    pub fn select_event(&mut self, index: usize) {
        if let Some(event) = self.view.as_ref().and_then(|view| view.trace.get(index)) {
            self.selection.event = Some(index);
            self.selection.step = Some(event.step.clone());
        }
    }
}

fn build_view(project: &Project, card_id: &str) -> rlab_core::Result<CardView> {
    let Some(card) = project.card(card_id) else {
        return Err(rlab_core::Error::UnknownCard(card_id.to_string()));
    };
    let playbook = project.playbook(card)?;
    let trace = project.trace(card_id)?;
    let nodes = flow::build(&playbook, card, &trace);
    Ok(CardView {
        card_id: card_id.to_string(),
        playbook,
        trace,
        nodes,
    })
}

/// Progress for every card, plus a message for each card whose playbook or trace
/// could not be read.
fn card_progress(project: &Project) -> (HashMap<String, Progress>, Vec<String>) {
    let mut progress = HashMap::new();
    let mut problems = Vec::new();
    for card in &project.cards {
        let loaded = project
            .playbook(card)
            .and_then(|playbook| Ok((playbook, project.trace(&card.meta.id)?)));
        let (playbook, trace) = match loaded {
            Ok(pair) => pair,
            Err(err) => {
                problems.push(format!("{}: {err}", card.meta.id));
                continue;
            }
        };
        let nodes = flow::build(&playbook, card, &trace);
        let done = nodes.iter().filter(|n| n.state == NodeState::Done).count();
        let current = nodes
            .iter()
            .find(|n| n.state != NodeState::Done)
            .map_or(NodeState::Done, |n| n.state);
        progress.insert(
            card.meta.id.clone(),
            Progress {
                done,
                total: nodes.len(),
                current,
            },
        );
    }
    (progress, problems)
}

/// The agent ids in the saved-conversations file, whichever backend they are under
/// (Codex and AGY keys carry a `codex/` or `agy/` prefix).
fn worked_on(
    sessions: &std::collections::BTreeMap<String, String>,
) -> std::collections::HashSet<String> {
    sessions
        .keys()
        .map(|key| key.rsplit('/').next().unwrap_or(key).to_string())
        .collect()
}
