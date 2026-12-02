//! Board, workflow graph and playbook (docs/ui-inventory.md §3, §5, §6).

pub mod eta;
#[cfg(test)]
mod fixture;
mod graph;
mod list;
mod playbook;
pub mod selection;
mod status;

use std::path::PathBuf;

use hlab_app::graph::{clear_positions, load_positions, save_positions};
use hlab_core::project::settings;
use tauri::State;

use crate::engine::Engine;

/// The workflow's major steps and substeps with their live status, then planners and
/// earlier tasks.
#[tauri::command]
#[specta::specta]
pub async fn board(engine: State<'_, Engine>) -> Result<list::BoardView, String> {
    let root = root_of(&engine).await?;
    // Unreadable settings are reported by the status bar; the board falls back to the
    // defaults so it still shows the workflow.
    let agent_settings = settings::load(&root).unwrap_or_default();
    engine
        .read(move |workspace| list::board_of(workspace, &agent_settings))
        .await
}

/// The selected card's playbook: the workflow graph and its substep for a workflow task,
/// and its steps.
#[tauri::command]
#[specta::specta]
pub async fn playbook(engine: State<'_, Engine>) -> Result<playbook::PlaybookView, String> {
    let (root, parts) = engine
        .read(|workspace| (workspace.root.clone(), playbook::playbook_of(workspace)))
        .await?;
    let positions = load_positions(&root);
    Ok(parts.finish(&positions))
}

/// Unfold a playbook step's events, or fold the one already open.
#[tauri::command]
#[specta::specta]
pub async fn toggle_step(engine: State<'_, Engine>, step_id: String) -> Result<(), String> {
    engine
        .call(move |workspace| playbook::toggle_step(&mut workspace.selection, &step_id))
        .await
}

/// Keep a graph tile where the researcher dropped it.
#[tauri::command]
#[specta::specta]
pub async fn move_graph_tile(
    engine: State<'_, Engine>,
    substep_id: String,
    x: f64,
    y: f64,
) -> Result<(), String> {
    let root = root_of(&engine).await?;
    let mut positions = load_positions(&root);
    positions.insert(substep_id, graph::dropped_at(x, y));
    save_positions(&root, &positions)
        .map_err(|err| format!("Could not save where the tile was moved: {err}"))
}

/// Put every graph tile back where the automatic layout places it.
#[tauri::command]
#[specta::specta]
pub async fn reset_graph_layout(engine: State<'_, Engine>) -> Result<(), String> {
    let root = root_of(&engine).await?;
    clear_positions(&root).map_err(|err| format!("Could not reset the graph layout: {err}"))
}

async fn root_of(engine: &Engine) -> Result<PathBuf, String> {
    engine.read(|workspace| workspace.root.clone()).await
}
