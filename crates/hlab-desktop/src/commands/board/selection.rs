//! Acting on several substeps at once: what the selected substeps allow (for the
//! right-click menu's counts) and carrying out one action on each of them.

use hlab_app::agents::AgentCommand;
use hlab_app::workspace::Workspace;
use hlab_app::workspace::substep_status::Toggle;
use hlab_core::types::Status;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::status::BackendChoice;
use crate::engine::Engine;

/// Which of the selected substeps each action applies to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SelectionOptions {
    pub can_start: Vec<String>,
    pub can_stop: Vec<String>,
    /// Waiting for its independent check, with none running.
    pub can_check: Vec<String>,
    pub titles: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SelectionAction {
    Start,
    Stop,
    RunOn { backend: BackendChoice },
    CheckAgain,
}

fn options(workspace: &Workspace, cards: &[String]) -> SelectionOptions {
    let mut options = SelectionOptions::default();
    let project = workspace.project.as_ref();
    for card in cards {
        let Some(found) = project.and_then(|project| project.card(card)) else {
            continue;
        };
        options.titles.push(found.meta.title.clone());
        match workspace.substep_toggle(card) {
            Some(Toggle::Start) => options.can_start.push(card.clone()),
            Some(Toggle::Stop | Toggle::Cancel) => options.can_stop.push(card.clone()),
            None => {}
        }
        if found.meta.status == Status::Check && !workspace.checks.is_running(card) {
            options.can_check.push(card.clone());
        }
    }
    options
}

/// Carry out `action` on each selected substep it applies to; returns what was done.
fn apply(workspace: &mut Workspace, cards: &[String], action: SelectionAction) -> String {
    let options = options(workspace, cards);
    let count = |n: usize| {
        if n == 1 {
            "1 substep".to_string()
        } else {
            format!("{n} substeps")
        }
    };
    match action {
        SelectionAction::Start => {
            for card in &options.can_start {
                workspace.command(card, AgentCommand::Start);
            }
            format!("Started {}.", count(options.can_start.len()))
        }
        SelectionAction::Stop => {
            for card in &options.can_stop {
                workspace.command(card, AgentCommand::Stop);
            }
            format!("Stopped {}.", count(options.can_stop.len()))
        }
        SelectionAction::RunOn { backend } => {
            let known: Vec<&String> = cards
                .iter()
                .filter(|card| {
                    workspace
                        .project
                        .as_ref()
                        .is_some_and(|project| project.card(card).is_some())
                })
                .collect();
            for card in &known {
                workspace.set_substep_backend(card, backend.into());
            }
            format!(
                "{} now run on {}.",
                count(known.len()),
                hlab_core::types::AgentBackend::from(backend).label()
            )
        }
        SelectionAction::CheckAgain => {
            for card in &options.can_check {
                workspace.start_check(card);
            }
            format!("Started the check of {}.", count(options.can_check.len()))
        }
    }
}

/// What the selected substeps allow.
#[tauri::command]
#[specta::specta]
pub async fn selection_options(
    engine: State<'_, Engine>,
    card_ids: Vec<String>,
) -> Result<SelectionOptions, String> {
    engine
        .read(move |workspace| options(workspace, &card_ids))
        .await
}

/// Carry out one action on the selected substeps.
#[tauri::command]
#[specta::specta]
pub async fn selection_act(
    engine: State<'_, Engine>,
    card_ids: Vec<String>,
    action: SelectionAction,
) -> Result<String, String> {
    engine
        .call(move |workspace| {
            let before = workspace.error.clone();
            let done = apply(workspace, &card_ids, action);
            match workspace.error.take() {
                Some(error) if Some(&error) != before.as_ref() => Err(error),
                other => {
                    workspace.error = other;
                    Ok(done)
                }
            }
        })
        .await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::board::fixture;

    fn workspace(root: &std::path::Path) -> Workspace {
        fixture::workflow(root);
        Workspace::open(root, std::sync::Arc::new(|| {}))
    }

    #[test]
    fn only_substeps_that_can_start_are_counted_for_start() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = workspace(dir.path());
        let cards: Vec<String> = workspace
            .project
            .as_ref()
            .unwrap()
            .cards
            .iter()
            .map(|card| card.meta.id.clone())
            .collect();
        let options = options(&workspace, &cards);
        assert_eq!(options.titles.len(), cards.len());
        assert!(options.can_stop.is_empty(), "no agent runs in the fixture");
        for card in &options.can_start {
            assert_eq!(workspace.substep_toggle(card), Some(Toggle::Start));
        }
    }

    #[test]
    fn unknown_cards_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = workspace(dir.path());
        let options = options(&workspace, &["nope".to_string()]);
        assert_eq!(options, SelectionOptions::default());
    }
}
