//! What the studio currently shows: the loaded project, the selected card's flow and
//! trace, and the selection. Everything is rebuilt from files on reload.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rlab_core::project::Project;
use rlab_core::project::flow::{self, FlowNode, NodeState};
use rlab_core::project::playbook::Playbook;
use rlab_core::project::trace::TraceEvent;

use crate::agent::live::LiveSession;
use crate::agent::panel::AgentSettings;
use crate::review::checks::Checks;
use crate::runs::monitor::Monitor;
use crate::runs::panel::RunsView;
use crate::settings::window::Settings;
use crate::workspace::new_card::NewCard;
use crate::workspace::projects::{self, NewProject, Request};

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

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum RightTab {
    #[default]
    Agent,
    Step,
    Runs,
}

#[derive(Default)]
pub struct Selection {
    pub card: Option<String>,
    pub step: Option<String>,
    pub event: Option<usize>,
}

pub struct Studio {
    pub root: PathBuf,
    pub project: Option<Project>,
    pub progress: HashMap<String, Progress>,
    pub view: Option<CardView>,
    pub selection: Selection,
    pub error: Option<String>,
    pub live: HashMap<String, LiveSession>,
    pub agent: AgentSettings,
    pub right_tab: RightTab,
    pub checks: Checks,
    pub monitor: Option<Monitor>,
    pub runs_view: RunsView,
    pub new_card: NewCard,
    pub settings: Settings,
    /// Cards waiting for an agent slot (`[agents] max_sessions`).
    pub start_queue: std::collections::VecDeque<String>,
    pub new_project: NewProject,
    /// The researcher's first instruction for cards whose agent is about to start.
    pub first_prompts: HashMap<String, String>,
    pub git: crate::git::window::GitWindow,
    pub data: crate::data::window::DataWindow,
    pub playbooks: crate::settings::playbooks::PlaybookEditor,
    pub deck: crate::deck::panel::DeckPanel,
    /// Branch and changed-file count for the top bar, refreshed on reload.
    pub git_summary: Option<(String, usize)>,
}

impl Studio {
    pub fn open(root: &Path) -> Studio {
        let mut studio = Studio {
            root: root.to_path_buf(),
            project: None,
            progress: HashMap::new(),
            view: None,
            selection: Selection::default(),
            error: None,
            live: HashMap::new(),
            agent: AgentSettings::default(),
            right_tab: RightTab::default(),
            checks: Checks::default(),
            monitor: None,
            runs_view: RunsView::default(),
            new_card: NewCard::default(),
            settings: Settings::default(),
            start_queue: std::collections::VecDeque::new(),
            new_project: NewProject::default(),
            first_prompts: HashMap::new(),
            git: crate::git::window::GitWindow::default(),
            data: crate::data::window::DataWindow::default(),
            playbooks: crate::settings::playbooks::PlaybookEditor::default(),
            deck: crate::deck::panel::DeckPanel::default(),
            git_summary: None,
        };
        studio.reload();
        studio
    }

    /// Whether the open folder is an rlab project.
    pub fn has_project(&self) -> bool {
        projects::is_project(&self.root)
    }

    /// Open or create a project. Agents of the previous project are stopped: their
    /// conversations stay on disk and resume when that project is opened again.
    pub fn handle(&mut self, request: Request) {
        let root = match request {
            Request::Open(root) => root,
            Request::Create(root) => {
                let global = rlab_core::project::rules::global_dir();
                if let Err(err) = std::fs::create_dir_all(&root)
                    .map_err(|err| err.to_string())
                    .and_then(|()| {
                        rlab_core::project::scaffold::init(&root, global.as_deref())
                            .map_err(|err| err.to_string())
                    })
                {
                    self.error = Some(format!("Could not create the project: {err}"));
                    return;
                }
                // A new project starts with a card, so open the dialog straight away.
                self.new_card.open = true;
                root
            }
        };
        self.switch_to(&root);
    }

    fn switch_to(&mut self, root: &Path) {
        self.live.clear();
        self.start_queue.clear();
        self.checks = Checks::default();
        self.monitor = None;
        self.git = crate::git::window::GitWindow::default();
        self.data = crate::data::window::DataWindow::default();
        self.view = None;
        self.selection = Selection::default();
        self.root = root.to_path_buf();
        if let Err(err) = projects::remember(root) {
            self.error = Some(format!("Could not save the recent projects list: {err}"));
        }
        self.reload();
    }

    /// Re-read the project from disk, keeping the selection where it still exists.
    pub fn reload(&mut self) {
        self.git_summary = crate::git::window::summary(&self.root);
        match Project::load(&self.root) {
            Ok(project) => {
                let (progress, problems) = card_progress(&project);
                self.progress = progress;
                self.project = Some(project);
                self.error = (!problems.is_empty()).then(|| problems.join("\n"));
            }
            Err(err) => {
                self.project = None;
                self.error = Some(err.to_string());
            }
        }
        let fallback = self
            .project
            .as_ref()
            .and_then(|project| project.cards.first())
            .map(|card| card.meta.id.clone());
        let card = self.selection.card.clone().or(fallback);
        if let Some(card_id) = card {
            self.select_card(&card_id);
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
        let Some(project) = &self.project else {
            return;
        };
        match build_view(project, card_id) {
            Ok(view) => self.view = Some(view),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    pub fn select_event(&mut self, index: usize) {
        self.selection.event = Some(index);
        if let Some(view) = &self.view {
            self.selection.step = view.trace.get(index).map(|event| event.step.clone());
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
