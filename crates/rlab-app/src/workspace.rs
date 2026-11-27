//! Shared project state and background work for studio frontends.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rlab_core::checker::verdict::CheckRecord;
use rlab_core::project::Project;

use rlab_core::project::flow::{self, FlowNode, NodeState};
use rlab_core::project::plan::{self, Draft, WorkflowManifest};
use rlab_core::project::playbook::Playbook;
use rlab_core::project::trace::TraceEvent;

use crate::Waker;
use crate::agents::{AgentCommand, AgentContext, Agents};
use crate::checks::Checks;
use crate::monitor::Monitor;
use crate::projects::{self, Request};
use rlab_core::types::Status;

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
    pub monitor: Option<Monitor>,
    /// Work cut off when rlab last closed, offered for resuming.
    pub interrupted: crate::interrupted::Interrupted,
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
            waker,
        };
        workspace.reload();
        if workspace.has_project() {
            match crate::interrupted::Interrupted::load(root) {
                Ok(interrupted) => workspace.interrupted = interrupted,
                Err(err) => workspace.error = Some(format!("Cannot read what was working: {err}")),
            }
        }
        workspace
    }

    /// Resume `cards`, which were working when rlab last closed.
    pub fn resume_interrupted(&mut self, cards: &[String]) {
        for card in cards {
            self.command(
                card,
                AgentCommand::StartWith(crate::interrupted::RESUME_MESSAGE.to_string()),
            );
        }
        self.interrupted.settle(cards);
    }

    /// Forget the interrupted work without resuming it.
    pub fn dismiss_interrupted(&mut self) {
        let all = self.interrupted.pending.clone();
        self.interrupted.settle(&all);
    }

    /// Cards that can be resumed or started now: interrupted sessions, stopped/snoozed/idle
    /// live sessions for unfinished work, and ready unfinished workflow substeps.
    pub fn resumable_agents(&self) -> Vec<String> {
        use crate::agents::state::AgentState;
        let mut cards = Vec::new();
        let mut push_unique = |id: String| {
            if !cards.contains(&id) {
                cards.push(id);
            }
        };
        let is_active_or_waiting = |card: &str| {
            matches!(
                self.agents.state(card),
                AgentState::Working { .. } | AgentState::NeedsYou | AgentState::Queued
            )
        };
        let is_unfinished = |card: &str| {
            card == crate::agents::LEAD_ID
                || self
                    .project
                    .as_ref()
                    .and_then(|p| p.card(card))
                    .is_some_and(|c| matches!(c.meta.status, Status::Plan | Status::Implement))
        };
        for card in &self.interrupted.pending {
            if !is_active_or_waiting(card) && is_unfinished(card) {
                push_unique(card.clone());
            }
        }
        let mut resumable_live: Vec<String> = self
            .agents
            .live
            .iter()
            .filter(|(id, live)| {
                !self.agents.is_queued(id)
                    && is_unfinished(id)
                    && (!live.running()
                        || live.snooze_until.is_some()
                        || (id.as_str() != crate::agents::LEAD_ID && live.is_idle()))
            })
            .map(|(id, _)| id.clone())
            .collect();
        resumable_live.sort();
        for card in resumable_live {
            push_unique(card);
        }
        if let (Some(project), Some(workflow)) = (&self.project, &self.workflow) {
            let completed = workflow.completed(project);
            for step in workflow.ready_substeps(&completed) {
                let Some(card_id) = workflow.task_of(&step.id) else {
                    continue;
                };
                let Some(card) = project.card(card_id) else {
                    continue;
                };
                if matches!(card.meta.status, Status::Plan | Status::Implement)
                    && !is_active_or_waiting(card_id)
                {
                    push_unique(card_id.to_string());
                }
            }
        }
        cards
    }

    /// Resume every interrupted, stopped, snoozed, idle, or ready workflow agent. Returns how
    /// many agents were resumed or queued.
    pub fn resume_all_agents(&mut self) -> usize {
        let targets = self.resumable_agents();
        for card in &targets {
            let was_interrupted = self.interrupted.pending.iter().any(|p| p == card);
            if let Some(live) = self.agents.live.get_mut(card) {
                live.snooze_until = None;
            }
            let command = if card == crate::agents::LEAD_ID && !was_interrupted {
                AgentCommand::Start
            } else if was_interrupted {
                AgentCommand::StartWith(crate::interrupted::RESUME_MESSAGE.to_string())
            } else if let Some(c) = self.project.as_ref().and_then(|p| p.card(card)) {
                AgentCommand::StartWith(crate::agents::resume_prompt_for(&self.root, c))
            } else {
                AgentCommand::StartWith("Continue where you left off.".to_string())
            };
            self.command(card, command);
        }
        self.interrupted.settle(&targets);
        targets.len()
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

    /// Save a per-substep backend override (clearing it when it matches the project
    /// default) and switch any live session for `card_id` to `backend`.
    pub fn set_substep_backend(
        &mut self,
        card_id: &str,
        backend: rlab_core::types::AgentBackend,
    ) {
        let project_default = rlab_core::project::settings::load(&self.root)
            .map(|settings| settings.runs_on)
            .unwrap_or_default();
        let override_value = (backend != project_default).then_some(backend);
        if let Err(err) = rlab_core::project::settings::save_substep_backend(
            &self.root,
            card_id,
            override_value,
        ) {
            self.error = Some(err.to_string());
            return;
        }
        if let Some(live) = self.agents.live.get(card_id)
            && live.backend() != backend
        {
            self.command(card_id, AgentCommand::SwitchBackend(backend));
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

    /// Collect agent output, finished runs and checks. Returns whether anything changed
    /// that the window should show.
    pub fn tick(&mut self) -> bool {
        if !self.has_project() {
            return false;
        }
        let monitor = self
            .monitor
            .get_or_insert_with(|| Monitor::start(self.root.clone(), self.waker.clone()));
        let finished = monitor.drain();
        let mut changed = !finished.is_empty();
        for (card, run, code) in finished {
            self.agents.run_finished(&card, &run, code);
        }
        let ctx = AgentContext {
            root: &self.root,
            project: self.project.as_ref(),
            waker: &self.waker,
        };
        changed |= self.agents.pump(&ctx);
        if let Some(error) = self.agents.drain_queue(&ctx) {
            self.error = Some(error);
        }
        let records = self.checks.finished();
        changed |= !records.is_empty();
        for (card, record) in records {
            tell_agent(self, &card, &record);
            if record.passed
                && let Err(err) = crate::autocommit::after_check_passed(&self.root, &card)
            {
                self.error = Some(format!("Automatic commit of {card} failed: {err}"));
            }
        }
        if changed {
            self.reload();
        }
        if let Some(project) = &self.project
            && self.agents.release_inactive_slots(project) > 0
        {
            let ctx = AgentContext {
                root: &self.root,
                project: self.project.as_ref(),
                waker: &self.waker,
            };
            if let Some(error) = self.agents.drain_queue(&ctx) {
                self.error = Some(error);
            }
            changed = true;
        }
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
        self.start_ready_workflow_tasks();
        let working = self.agents.working_cards();
        if let Err(err) = self.interrupted.track(&self.root, working) {
            self.error = Some(format!("Cannot record what is working: {err}"));
        }
        changed
    }

    fn start_ready_workflow_tasks(&mut self) {
        let (Some(project), Some(workflow)) = (&self.project, &self.workflow) else {
            return;
        };
        let completed = workflow.completed(project);
        let ready = workflow
            .ready_substeps(&completed)
            .filter_map(|step| {
                let card_id = workflow.task_of(&step.id)?;
                let card = project.card(card_id)?;
                let has_session = rlab_core::agent::registry::has_saved_session(&self.root, card_id)
                    .unwrap_or(false);
                let pending_resume = self.interrupted.pending.iter().any(|p| p == card_id);
                (matches!(card.meta.status, Status::Plan | Status::Implement)
                    && !self.agents.live.contains_key(card_id)
                    && !self.agents.is_queued(card_id)
                    && !has_session
                    && !pending_resume)
                .then(|| card_id.to_string())
            })
            .collect::<Vec<_>>();
        let ctx = AgentContext {
            root: &self.root,
            project: self.project.as_ref(),
            waker: &self.waker,
        };
        for card_id in ready {
            if let Some(error) = self.agents.request_start(&ctx, &card_id) {
                self.error = Some(error);
            }
        }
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
const MAX_AUTO_ROUNDS: u32 = 3;
fn tell_agent(studio: &mut Workspace, card_id: &str, record: &CheckRecord) {
    let report = format!("research/checks/{card_id}/{:03}.md", record.number);
    if record.passed {
        if let Some(live) = studio.agents.live.get_mut(card_id) {
            live.notice(
                &format!("Checker passed the card ({report}). It is done."),
                false,
            );
            live.release_slot();
        }
        return;
    }
    if record.number > MAX_AUTO_ROUNDS {
        if let Some(live) = studio.agents.live.get_mut(card_id) {
            live.notice(
                &format!("Checker failed the card ({report}). Decide how to proceed."),
                true,
            );
        }
        return;
    }
    let current_step = Project::load(&studio.root)
        .ok()
        .and_then(|project| project.card(card_id).map(|card| card.meta.step.clone()))
        .unwrap_or_else(|| "work".to_string());
    let prompt =
        rlab_core::agent::harness_policy::remediation_prompt(card_id, &current_step, record);
    if let Some(live) = studio.agents.live.get_mut(card_id)
        && live.running()
    {
        live.send(&prompt);
    } else {
        studio.command(card_id, AgentCommand::StartWith(prompt));
    }
}
