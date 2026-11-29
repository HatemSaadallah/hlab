//! The window's frame: which project is open, its cards for the board, and selection.

use std::path::PathBuf;

use rlab_app::workspace::Workspace;
use rlab_core::project::flow::NodeState;
use rlab_core::types::Status;
use serde::Serialize;
use tauri::State;

use crate::engine::Engine;

#[derive(Debug, Clone, Copy, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum CardStatus {
    Plan,
    Implement,
    Check,
    Done,
    Stale,
    Blocked,
    NeedsYou,
    Abandoned,
}

impl From<Status> for CardStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::Plan => CardStatus::Plan,
            Status::Implement => CardStatus::Implement,
            Status::Check => CardStatus::Check,
            Status::Done => CardStatus::Done,
            Status::Stale => CardStatus::Stale,
            Status::Blocked => CardStatus::Blocked,
            Status::NeedsYou => CardStatus::NeedsYou,
            Status::Abandoned => CardStatus::Abandoned,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum StepState {
    Pending,
    Active,
    Done,
    Failed,
    NeedsYou,
    Stale,
}

impl From<NodeState> for StepState {
    fn from(state: NodeState) -> Self {
        match state {
            NodeState::Pending => StepState::Pending,
            NodeState::Active => StepState::Active,
            NodeState::Done => StepState::Done,
            NodeState::Failed => StepState::Failed,
            NodeState::NeedsYou => StepState::NeedsYou,
            NodeState::Stale => StepState::Stale,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CardProgress {
    pub done: u32,
    pub total: u32,
    pub current: StepState,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CardRow {
    pub id: String,
    pub title: String,
    /// `experiment`, `finetune`, …
    pub kind: String,
    pub status: CardStatus,
    /// The playbook step it is on.
    pub step: String,
    pub progress: Option<CardProgress>,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub root: String,
    /// The project's display name (`[project] name` in .rlab/rlab.toml), else its folder's.
    pub name: String,
    pub has_project: bool,
    pub error: Option<String>,
    pub cards: Vec<CardRow>,
    pub selected_card: Option<String>,
}

fn overview_of(workspace: &Workspace) -> Overview {
    let cards = workspace.project.as_ref().map_or_else(Vec::new, |project| {
        project
            .cards
            .iter()
            .map(|card| {
                let progress = workspace
                    .progress
                    .get(&card.meta.id)
                    .map(|progress| CardProgress {
                        done: progress.done as u32,
                        total: progress.total as u32,
                        current: progress.current.into(),
                    });
                CardRow {
                    id: card.meta.id.clone(),
                    title: card.meta.title.clone(),
                    kind: serde_json::to_value(card.meta.kind)
                        .ok()
                        .and_then(|value| value.as_str().map(str::to_string))
                        .unwrap_or_default(),
                    status: card.meta.status.into(),
                    step: card.meta.step.clone(),
                    progress,
                    parent: card.meta.parent.clone(),
                }
            })
            .collect()
    });
    Overview {
        root: workspace.root.display().to_string(),
        // An unreadable config shows the folder's name; the settings dialog reports why.
        name: rlab_app::projects::display_name(&workspace.root)
            .unwrap_or_else(|_| rlab_app::projects::folder_name(&workspace.root)),
        has_project: workspace.has_project(),
        error: workspace.error.clone(),
        cards,
        selected_card: workspace.selection.card.clone(),
    }
}

/// The open project and its cards.
#[tauri::command]
#[specta::specta]
pub async fn overview(engine: State<'_, Engine>) -> Result<Overview, String> {
    engine.read(overview_of).await
}

#[tauri::command]
#[specta::specta]
pub async fn select_card(engine: State<'_, Engine>, card_id: String) -> Result<(), String> {
    engine
        .call(move |workspace| workspace.select_card(&card_id))
        .await
}

/// Clear the error shown across the top of the window.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_error(engine: State<'_, Engine>) -> Result<(), String> {
    engine.call(|workspace| workspace.error = None).await
}

/// Open the project in `root` in place of the current one.
#[tauri::command]
#[specta::specta]
pub async fn open_project(engine: State<'_, Engine>, root: String) -> Result<(), String> {
    let root = PathBuf::from(root);
    if !root.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }
    engine.open(root)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn the_top_bar_shows_the_configured_project_name() {
        let dir = tempfile::tempdir().unwrap();
        rlab_core::project::scaffold::init(dir.path(), None).unwrap();
        let config = rlab_core::project::layout::config_path(dir.path());
        let text = std::fs::read_to_string(&config).unwrap();
        std::fs::write(
            &config,
            format!("{text}\n[project]\nname = \"LPL reproduction\"\n"),
        )
        .unwrap();
        let workspace = Workspace::open(dir.path(), Arc::new(|| {}));
        assert_eq!(overview_of(&workspace).name, "LPL reproduction");
    }

    #[test]
    fn a_folder_without_a_project_has_no_cards() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path(), Arc::new(|| {}));
        let overview = overview_of(&workspace);
        assert!(!overview.has_project);
        assert!(overview.cards.is_empty());
        assert_eq!(
            overview.name,
            dir.path().file_name().unwrap().to_string_lossy()
        );
    }
}
