//! Timeline, Runs, Review and Decision log tabs (docs/ui-inventory.md §14, §15, §16, §19),
//! and the event list under a playbook step.
//!
//! Each command takes what it needs from the workspace in one quick engine job, then
//! reads files and shapes the view on a blocking task so the engine never waits on disk.

mod decisions;
mod events;
mod fold;
mod metrics;
pub mod open;
mod review;
mod run_events;
mod runs;
mod text;
mod timeline;
mod tools;

#[cfg(test)]
mod fixture;

use std::collections::HashMap;

use rlab_app::workspace::Workspace;
use tauri::State;
use tauri_plugin_opener::OpenerExt;

use crate::engine::Engine;
use decisions::{DecisionFilter, DecisionLogView};
use fold::TimelineFilter;
use review::ReviewView;
use runs::{RunCharts, RunsView};
use timeline::{StepEventsView, TimelineView};

async fn off_engine<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("Reading the project stopped unexpectedly: {err}"))?
}

fn selected(workspace: &Workspace) -> Option<String> {
    workspace.selection.card.clone()
}

fn card_title(workspace: &Workspace, card_id: &str) -> String {
    workspace
        .project
        .as_ref()
        .and_then(|project| project.card(card_id))
        .map_or_else(|| card_id.to_string(), |card| card.meta.title.clone())
}

/// The selected card's events in plain language, grouped by step, newest first.
#[tauri::command]
#[specta::specta]
pub async fn timeline(
    engine: State<'_, Engine>,
    filter: TimelineFilter,
) -> Result<TimelineView, String> {
    let snapshot = engine
        .read(|workspace| selected(workspace).map(|card| timeline::snapshot(workspace, &card)))
        .await?;
    match snapshot {
        None => Ok(timeline::no_card(filter)),
        Some(snapshot) => {
            let snapshot = snapshot?;
            off_engine(move || Ok(timeline::timeline_of(&snapshot, filter))).await
        }
    }
}

/// The latest key events of one playbook step.
#[tauri::command]
#[specta::specta]
pub async fn step_events(
    engine: State<'_, Engine>,
    card_id: String,
    step_id: String,
) -> Result<StepEventsView, String> {
    let snapshot = engine
        .read(move |workspace| timeline::snapshot(workspace, &card_id))
        .await??;
    off_engine(move || Ok(timeline::step_events_of(&snapshot, &step_id))).await
}

/// The selected card's runs, newest first, with their measurements.
#[tauri::command]
#[specta::specta]
pub async fn card_runs(engine: State<'_, Engine>) -> Result<RunsView, String> {
    let (root, card) = engine
        .read(|workspace| {
            let card = selected(workspace).map(|id| {
                let title = card_title(workspace, &id);
                (id, title)
            });
            (workspace.root.clone(), card)
        })
        .await?;
    let Some((card_id, title)) = card else {
        return Ok(runs::no_card());
    };
    off_engine(move || runs::runs_of(&root, &card_id, &title)).await
}

/// Every series of one run that was logged more than once, ready to plot.
#[tauri::command]
#[specta::specta]
pub async fn run_charts(
    engine: State<'_, Engine>,
    card_id: String,
    run: String,
) -> Result<RunCharts, String> {
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    off_engine(move || runs::charts_of(&root, &card_id, &run)).await
}

/// Show a run's folder in the file manager.
#[tauri::command]
#[specta::specta]
pub async fn open_run_folder(
    app: tauri::AppHandle,
    engine: State<'_, Engine>,
    card_id: String,
    run: String,
) -> Result<(), String> {
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    let folder = off_engine(move || runs::run_folder(&root, &card_id, &run)).await?;
    app.opener()
        .open_path(folder.display().to_string(), None::<&str>)
        .map_err(|err| format!("Could not open {}: {err}", folder.display()))
}

/// The selected card's gates and its latest independent check.
#[tauri::command]
#[specta::specta]
pub async fn card_review(engine: State<'_, Engine>) -> Result<ReviewView, String> {
    let (root, state) = engine
        .read(|workspace| {
            let state = selected(workspace).map(|card| review::review_state(workspace, &card));
            (workspace.root.clone(), state)
        })
        .await?;
    let Some(state) = state else {
        return Ok(review::no_card());
    };
    let state = state?;
    off_engine(move || Ok(review::with_verdict(state, &root))).await
}

/// Start the independent check of a card that is waiting for it.
#[tauri::command]
#[specta::specta]
pub async fn start_review_check(engine: State<'_, Engine>, card_id: String) -> Result<(), String> {
    engine
        .call(move |workspace| {
            let state = review::review_state(workspace, &card_id)?;
            if state.checking {
                return Err("The independent check is already running".to_string());
            }
            if !state.can_start {
                return Err("This card is not waiting for an independent check".to_string());
            }
            workspace.start_check(&card_id);
            Ok(())
        })
        .await?
}

/// The project's decision log under one filter, narrowed to entries mentioning `query`.
#[tauri::command]
#[specta::specta]
pub async fn decision_log(
    engine: State<'_, Engine>,
    filter: DecisionFilter,
    query: String,
) -> Result<DecisionLogView, String> {
    let (root, titles) = engine
        .read(|workspace| {
            let titles: HashMap<String, String> = workspace
                .project
                .iter()
                .flat_map(|project| &project.cards)
                .map(|card| (card.meta.id.clone(), card.meta.title.clone()))
                .collect();
            (workspace.root.clone(), titles)
        })
        .await?;
    off_engine(move || decisions::log_of(&root, &titles, filter, &query)).await
}

/// Open `research/decision-log.md` in the researcher's editor.
#[tauri::command]
#[specta::specta]
pub async fn open_decision_log(
    app: tauri::AppHandle,
    engine: State<'_, Engine>,
) -> Result<(), String> {
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    let path = rlab_core::project::decisions::path(&root);
    if !path.exists() {
        return Err("The project has no decision log yet".to_string());
    }
    app.opener()
        .open_path(path.display().to_string(), None::<&str>)
        .map_err(|err| format!("Could not open {}: {err}", path.display()))
}

#[cfg(test)]
mod tests;

/// Accept a run's files that changed after it ended (e.g. metrics recovered from a running
/// job): fingerprint them again and record why in the decision log. Only the researcher
/// can do this, from the Runs tab.
#[tauri::command]
#[specta::specta]
pub async fn accept_run_files(
    engine: State<'_, Engine>,
    card_id: String,
    run: String,
    reason: String,
) -> Result<(), String> {
    if reason.trim().is_empty() {
        return Err("Say why these files can be trusted.".to_string());
    }
    let root = engine.read(|workspace| workspace.root.clone()).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let record = rlab_core::runs::record::list(&root, &card_id)
            .map_err(|err| err.to_string())?
            .into_iter()
            .find(|record| record.run == run)
            .ok_or_else(|| format!("{card_id} has no run {run}"))?;
        let changed = match rlab_core::runs::fingerprint::verify(&root, &record) {
            Ok(rlab_core::runs::fingerprint::Verdict::Changed(files)) => files.join(", "),
            Ok(_) => return Err(format!("{run}'s files have not changed.")),
            Err(err) => return Err(err.to_string()),
        };
        rlab_core::runs::fingerprint::reseal(&root, &record).map_err(|err| err.to_string())?;
        rlab_core::project::decisions::by_researcher(
            &root,
            Some(&card_id),
            &format!(
                "Accepted run {run}'s changed files ({changed}): {}",
                reason.trim()
            ),
        )
        .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| format!("Accepting the files stopped unexpectedly: {err}"))??;
    engine.call(|_| ()).await
}
