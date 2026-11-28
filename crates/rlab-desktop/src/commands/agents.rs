//! Substep feed, status cards, reopen, question popup, notifications, project chat, usage
//! limits, activity menu (docs/ui-inventory.md §2, §7, §8, §9, §12, §13, §27).
//!
//! The rules (what a message does, what a status means, which questions wait) live in
//! rlab-app; these commands shape them for the screens and carry out the researcher's
//! choices.

mod activity;
mod chat_items;
mod feed;
#[cfg(test)]
mod fixture;
mod panel;
mod status_card;

use std::path::{Path, PathBuf};

use rlab_app::agents::questions::chosen_answer;
use rlab_app::agents::{AgentCommand, LEAD_ID};
use rlab_app::workspace::Workspace;
use rlab_core::types::Model;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::engine::Engine;
use activity::{ActivitySummary, WaitingQuestionView};
use chat_items::Backend;
use feed::SubstepFeed;
use panel::{ChatPanel, EffortId};

/// Run `act` and hand back any error it raised, so the screen shows it next to the
/// control that caused it instead of in the window's error bar.
fn acting(workspace: &mut Workspace, act: impl FnOnce(&mut Workspace)) -> Result<(), String> {
    let before = workspace.error.clone();
    act(workspace);
    if workspace.error != before
        && let Some(error) = workspace.error.take()
    {
        workspace.error = before;
        return Err(error);
    }
    Ok(())
}

fn paths(attachments: Vec<String>) -> Vec<PathBuf> {
    attachments.into_iter().map(PathBuf::from).collect()
}

/// The selected substep's feed; `all` includes its whole conversation.
#[tauri::command]
#[specta::specta]
pub async fn substep_feed(
    engine: State<'_, Engine>,
    card_id: String,
    all: bool,
) -> Result<SubstepFeed, String> {
    engine
        .call(move |workspace| feed::substep_feed(workspace, &card_id, all))
        .await?
}

/// The project chat: the lead, or the planner while one is selected.
#[tauri::command]
#[specta::specta]
pub async fn chat_panel(engine: State<'_, Engine>) -> Result<ChatPanel, String> {
    engine.call(|workspace| panel::chat_panel(workspace)).await
}

/// What the top bar says is going on, and the list behind it.
#[tauri::command]
#[specta::specta]
pub async fn activity_summary(engine: State<'_, Engine>) -> Result<ActivitySummary, String> {
    engine
        .call(|workspace| activity::activity_summary(workspace))
        .await
}

/// Questions agents wait on, by card.
#[tauri::command]
#[specta::specta]
pub async fn waiting_questions(
    engine: State<'_, Engine>,
) -> Result<Vec<WaitingQuestionView>, String> {
    engine
        .call(|workspace| activity::waiting_questions(workspace))
        .await
}

/// A note to a substep's agent. Returns whether anything was sent.
#[tauri::command]
#[specta::specta]
pub async fn send_to_substep(
    engine: State<'_, Engine>,
    card_id: String,
    text: String,
    attachments: Vec<String>,
) -> Result<bool, String> {
    let files = paths(attachments);
    engine
        .call(move |workspace| {
            let mut sent = false;
            acting(workspace, |workspace| {
                sent = workspace.note_to_substep(&card_id, &text, &files);
            })
            .map(|()| sent)
        })
        .await?
}

/// Reopen a done substep with what should change; it is checked again afterwards.
#[tauri::command]
#[specta::specta]
pub async fn reopen_substep(
    engine: State<'_, Engine>,
    card_id: String,
    note: String,
) -> Result<(), String> {
    if note.trim().is_empty() {
        return Err("Say what should change first.".to_string());
    }
    engine
        .call(move |workspace| {
            acting(workspace, |workspace| {
                workspace.reopen_substep(&card_id, &note);
            })
        })
        .await?
}

/// The project chat's composer. Returns whether anything was sent.
#[tauri::command]
#[specta::specta]
pub async fn submit_chat(
    engine: State<'_, Engine>,
    card_id: String,
    text: String,
    attachments: Vec<String>,
) -> Result<bool, String> {
    let files = paths(attachments);
    engine
        .call(move |workspace| {
            let mut sent = false;
            acting(workspace, |workspace| {
                sent = workspace.submit_chat(&card_id, &text, &files);
            })
            .map(|()| sent)
        })
        .await?
}

/// Answer a question: the typed text, else the option picked.
#[tauri::command]
#[specta::specta]
pub async fn answer_question(
    engine: State<'_, Engine>,
    card_id: String,
    request_id: String,
    typed: String,
    selected: Option<String>,
) -> Result<(), String> {
    let answer = chosen_answer(&typed, selected.as_deref())?;
    engine
        .call(move |workspace| workspace.answer_question(&card_id, &request_id, answer))
        .await?
}

/// Allow or deny a permission request; denying a question skips it.
#[tauri::command]
#[specta::specta]
pub async fn resolve_request(
    engine: State<'_, Engine>,
    card_id: String,
    request_id: String,
    allow: bool,
) -> Result<(), String> {
    engine
        .call(move |workspace| workspace.resolve_request(&card_id, &request_id, allow))
        .await?
}

/// What the researcher can ask of an agent's session from its controls.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum AgentAction {
    Start,
    /// Nudge an idle agent, or start a stopped one where it left off.
    Continue,
    Stop,
    Interrupt,
    Snooze,
    CancelSnooze,
    SwitchModel {
        model: String,
    },
    SwitchEffort {
        effort: EffortId,
    },
    /// Carry on with another backend while this one is at its usage limit.
    ContinueWith {
        backend: Backend,
    },
}

impl From<AgentAction> for AgentCommand {
    fn from(action: AgentAction) -> Self {
        match action {
            AgentAction::Start => AgentCommand::Start,
            AgentAction::Continue => AgentCommand::Continue,
            AgentAction::Stop => AgentCommand::Stop,
            AgentAction::Interrupt => AgentCommand::Interrupt,
            AgentAction::Snooze => AgentCommand::Snooze,
            AgentAction::CancelSnooze => AgentCommand::CancelSnooze,
            AgentAction::SwitchModel { model } => AgentCommand::SwitchModel(Model::parse(&model)),
            AgentAction::SwitchEffort { effort } => AgentCommand::SwitchEffort(effort.into()),
            AgentAction::ContinueWith { backend } => AgentCommand::ContinueWith(backend.into()),
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn agent_action(
    engine: State<'_, Engine>,
    card_id: String,
    action: AgentAction,
) -> Result<(), String> {
    let command = AgentCommand::from(action);
    engine
        .call(move |workspace| acting(workspace, |workspace| workspace.command(&card_id, command)))
        .await?
}

/// Which backend a substep runs on; a running agent moves when its turn ends.
#[tauri::command]
#[specta::specta]
pub async fn set_substep_backend(
    engine: State<'_, Engine>,
    card_id: String,
    backend: Backend,
) -> Result<(), String> {
    engine
        .call(move |workspace| {
            acting(workspace, |workspace| {
                workspace.set_substep_backend(&card_id, backend.into());
            })
        })
        .await?
}

#[tauri::command]
#[specta::specta]
pub async fn retry_check(engine: State<'_, Engine>, card_id: String) -> Result<(), String> {
    engine
        .call(move |workspace| workspace.start_check(&card_id))
        .await
}

/// Mark a substep done without its independent check, recorded as skipped.
#[tauri::command]
#[specta::specta]
pub async fn skip_check(engine: State<'_, Engine>, card_id: String) -> Result<(), String> {
    engine
        .call(move |workspace| {
            acting(workspace, |workspace| {
                workspace.skip_check_by_researcher(&card_id);
            })
        })
        .await?
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub path: String,
    pub name: String,
    pub image: bool,
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "avif" | "bmp" | "gif" | "jpeg" | "jpg" | "png" | "svg" | "tif" | "tiff" | "webp"
            )
        })
}

fn attachment(path: String) -> Attachment {
    let as_path = Path::new(&path);
    let name = as_path
        .file_name()
        .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
    Attachment {
        image: is_image(as_path),
        name,
        path,
    }
}

/// Files picked to send with a message, as chips: their name and whether each is an image.
#[tauri::command]
#[specta::specta]
pub async fn describe_attachments(paths: Vec<String>) -> Result<Vec<Attachment>, String> {
    let mut seen = Vec::new();
    for path in paths {
        if !seen.iter().any(|known: &Attachment| known.path == path) {
            seen.push(attachment(path));
        }
    }
    Ok(seen)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum JumpTarget {
    /// Open the project chat.
    Chat,
    /// The card is selected; show its playbook.
    Card,
}

/// Go to an agent from the activity list: the lead is in the project chat, every other
/// agent in its card's feed.
#[tauri::command]
#[specta::specta]
pub async fn jump_to_agent(engine: State<'_, Engine>, agent: String) -> Result<JumpTarget, String> {
    if agent == LEAD_ID {
        return Ok(JumpTarget::Chat);
    }
    engine
        .call(move |workspace| {
            workspace.select_card(&agent);
            JumpTarget::Card
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachments_are_named_once_and_images_are_told_apart() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let chips = runtime
            .block_on(describe_attachments(vec![
                "/data/plot.PNG".into(),
                "/data/notes.txt".into(),
                "/data/plot.PNG".into(),
            ]))
            .unwrap();
        assert_eq!(chips.len(), 2);
        assert_eq!(chips[0].name, "plot.PNG");
        assert!(chips[0].image);
        assert!(!chips[1].image);
    }

    #[test]
    fn an_error_an_action_raises_is_returned_and_the_bar_keeps_its_own() {
        let mut fx = fixture::Fixture::new(&[]);
        fx.workspace.error = Some("older problem".into());
        let result = acting(&mut fx.workspace, |workspace| {
            workspace.error = Some("Cannot save the backend".into());
        });
        assert_eq!(result, Err("Cannot save the backend".to_string()));
        assert_eq!(fx.workspace.error.as_deref(), Some("older problem"));
    }

    #[test]
    fn a_switch_model_action_names_the_claude_model() {
        let command = AgentCommand::from(AgentAction::SwitchModel {
            model: "opus".into(),
        });
        assert!(matches!(command, AgentCommand::SwitchModel(Model::Opus)));
    }
}
