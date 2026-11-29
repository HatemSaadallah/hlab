//! The status bar and its popovers (§20, §21): what does the work, leads the project and
//! checks the work, the workflow's ETA, and quick edits for each. The window's close
//! button and tray live in `crate::tray` (§28).
//!
//! Reading a view takes the workspace facts in one quick engine job, and the settings
//! from a cache kept off the engine thread ([`cache`]). Each edit runs on the engine,
//! saves first, drops the cache and returns its error to the popover; the engine's
//! `changed` event then refreshes the footer.

mod badge;
mod cache;
mod checker;
mod choices;
mod edits;
pub mod eta;
/// Shared with the Settings dialog, which shows the same Claude usage limits.
pub mod facts;
mod footer;
mod menus;
mod models;

use std::path::PathBuf;
use std::sync::Arc;

use rlab_app::agents::LEAD_ID;
use rlab_app::workspace::Workspace;
use tauri::State;

use crate::engine::Engine;
use cache::SettingsSnapshot;
pub use choices::BackendChoice;
use choices::{CheckerBackendChoice, EffortChoice, PermissionChoice};
use eta::EtaDetails;
use facts::WorkspaceFacts;
use footer::StatusBarView;
use menus::{CheckerMenu, LeadMenu, WorkMenu};

/// The workspace's facts and the settings, read without holding up the engine.
async fn read(engine: &Engine) -> Result<(WorkspaceFacts, Arc<SettingsSnapshot>), String> {
    let facts = engine.read(WorkspaceFacts::of).await?;
    let root: PathBuf = facts.root.clone();
    let snapshot = tauri::async_runtime::spawn_blocking(move || cache::current(&root))
        .await
        .map_err(|err| format!("Could not read the settings: {err}"))?;
    Ok((facts, snapshot))
}

/// Run a footer edit on the workspace; see [`edits::reporting`].
async fn edit(
    engine: &Engine,
    change: impl FnOnce(&mut Workspace) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    engine
        .call(move |workspace| edits::reporting(workspace, change))
        .await?
}

/// Everything the status bar shows.
#[tauri::command]
#[specta::specta]
pub async fn status_bar(engine: State<'_, Engine>) -> Result<StatusBarView, String> {
    let (facts, snapshot) = read(&engine).await?;
    Ok(footer::status_bar_view(&facts, &snapshot))
}

#[tauri::command]
#[specta::specta]
pub async fn work_menu(engine: State<'_, Engine>) -> Result<WorkMenu, String> {
    let (facts, snapshot) = read(&engine).await?;
    Ok(menus::work_menu(&facts, &snapshot))
}

#[tauri::command]
#[specta::specta]
pub async fn lead_menu(engine: State<'_, Engine>) -> Result<LeadMenu, String> {
    let (facts, snapshot) = read(&engine).await?;
    Ok(menus::lead_menu(&facts, &snapshot))
}

#[tauri::command]
#[specta::specta]
pub async fn checker_menu(engine: State<'_, Engine>) -> Result<CheckerMenu, String> {
    let (_, snapshot) = read(&engine).await?;
    Ok(menus::checker_menu(&snapshot))
}

/// The workflow ETA's assumptions and each unfinished substep's time left.
#[tauri::command]
#[specta::specta]
pub async fn eta_details(engine: State<'_, Engine>) -> Result<EtaDetails, String> {
    let (facts, snapshot) = read(&engine).await?;
    let max_sessions = snapshot.agents.as_ref().map(|agents| agents.max_sessions);
    Ok(eta::eta_details(
        facts.eta.as_ref(),
        facts.eta_error.as_deref(),
        max_sessions,
    ))
}

/// Run one substep on `backend` from now on (its live agent moves between turns).
#[tauri::command]
#[specta::specta]
pub async fn set_substep_backend(
    engine: State<'_, Engine>,
    card_id: String,
    backend: BackendChoice,
) -> Result<(), String> {
    edit(&engine, move |workspace| {
        workspace.set_substep_backend(&card_id, backend.into());
        Ok(())
    })
    .await
}

/// The backend substeps without their own choice run on.
#[tauri::command]
#[specta::specta]
pub async fn set_project_backend(
    engine: State<'_, Engine>,
    backend: BackendChoice,
) -> Result<(), String> {
    edit(&engine, move |workspace| {
        workspace.set_project_backend(backend.into());
        Ok(())
    })
    .await
}

/// The work model on `backend`, shared by every substep; blank for the default.
#[tauri::command]
#[specta::specta]
pub async fn set_work_model(
    engine: State<'_, Engine>,
    backend: BackendChoice,
    model: String,
    now: bool,
) -> Result<(), String> {
    edit(&engine, move |workspace| {
        edits::set_work_model(workspace, backend.into(), &model, now)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn set_work_effort(
    engine: State<'_, Engine>,
    effort: EffortChoice,
) -> Result<(), String> {
    edit(&engine, move |workspace| {
        edits::set_work_effort(workspace, effort.into())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn set_permission_mode(
    engine: State<'_, Engine>,
    mode: PermissionChoice,
) -> Result<(), String> {
    edit(&engine, move |workspace| {
        edits::set_permission_mode(workspace, mode.into())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn set_lead_backend(
    engine: State<'_, Engine>,
    backend: BackendChoice,
) -> Result<(), String> {
    edit(&engine, move |workspace| {
        workspace.set_substep_backend(LEAD_ID, backend.into());
        Ok(())
    })
    .await
}

/// The lead's own model on `backend`; blank to use the work model.
#[tauri::command]
#[specta::specta]
pub async fn set_lead_model(
    engine: State<'_, Engine>,
    backend: BackendChoice,
    model: String,
) -> Result<(), String> {
    edit(&engine, move |workspace| {
        edits::set_lead_model(workspace, backend.into(), &model)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn set_checks_enabled(engine: State<'_, Engine>, enabled: bool) -> Result<(), String> {
    edit(&engine, move |workspace| {
        edits::set_checks_enabled(workspace, enabled)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn set_checker_backend(
    engine: State<'_, Engine>,
    backend: CheckerBackendChoice,
) -> Result<(), String> {
    edit(&engine, move |workspace| {
        edits::set_checker_backend(workspace, backend.into())
    })
    .await
}

/// The first checker's model; blank for the backend's default.
#[tauri::command]
#[specta::specta]
pub async fn set_checker_model(engine: State<'_, Engine>, model: String) -> Result<(), String> {
    edit(&engine, move |workspace| {
        edits::set_checker_model(workspace, &model)
    })
    .await
}

/// End a "continue with another backend" fallback before the limit resets.
#[tauri::command]
#[specta::specta]
pub async fn end_fallback(engine: State<'_, Engine>) -> Result<(), String> {
    edit(&engine, |workspace| {
        workspace.end_fallback();
        Ok(())
    })
    .await
}
