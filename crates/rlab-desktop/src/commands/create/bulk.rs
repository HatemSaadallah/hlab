//! Actions on many agents at once, from the resume banner and the Workflow and Agents
//! menus (§25, §30), plus About and Quit.

use rlab_app::agents::AgentCommand;
use rlab_app::workspace::{ResumeOutcome, Workspace};
use rlab_core::types::AgentBackend;
use tauri::State;

use crate::engine::Engine;

/// Resume these agents, which were working when rlab closed.
#[tauri::command]
#[specta::specta]
pub async fn resume_interrupted(
    engine: State<'_, Engine>,
    card_ids: Vec<String>,
) -> Result<(), String> {
    engine
        .call(move |workspace| {
            let before = workspace.error.clone();
            workspace.resume_interrupted(&card_ids);
            super::new_error(workspace, before)
        })
        .await?
}

/// Forget what was working when rlab closed, without resuming it.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_interrupted(engine: State<'_, Engine>) -> Result<(), String> {
    engine
        .call(|workspace| workspace.dismiss_interrupted())
        .await
}

/// Resume every stopped, idle or ready agent; returns what to tell the researcher.
#[tauri::command]
#[specta::specta]
pub async fn resume_all_agents(engine: State<'_, Engine>) -> Result<String, String> {
    engine
        .call(|workspace| {
            let before = workspace.error.clone();
            let outcome = workspace.resume_all_agents();
            super::new_error(workspace, before)?;
            Ok(resume_message(&outcome))
        })
        .await?
}

/// Stop every agent, the lead and the planner included; returns what to tell the
/// researcher.
#[tauri::command]
#[specta::specta]
pub async fn stop_all_agents(engine: State<'_, Engine>) -> Result<String, String> {
    engine.call(|workspace| Ok(stop_all(workspace))).await?
}

/// Stop the running workflow; unfinished substeps are marked abandoned.
#[tauri::command]
#[specta::specta]
pub async fn abandon_workflow(engine: State<'_, Engine>) -> Result<(), String> {
    engine
        .call(|workspace| {
            if workspace.workflow.is_none() {
                return Err("There is no workflow to abandon.".to_string());
            }
            let before = workspace.error.clone();
            workspace.abandon_workflow();
            super::new_error(workspace, before)
        })
        .await?
}

/// The About line.
#[tauri::command]
#[specta::specta]
pub async fn about_rlab() -> Result<String, String> {
    Ok(about())
}

#[tauri::command]
#[specta::specta]
pub async fn quit_app(app: tauri::AppHandle) -> Result<(), String> {
    app.exit(0);
    Ok(())
}

fn about() -> String {
    format!(
        "rlab {}: a studio for running coding agents on AI research.",
        env!("CARGO_PKG_VERSION")
    )
}

fn stop_all(workspace: &mut Workspace) -> String {
    let cards: Vec<String> = workspace.agents.live.keys().cloned().collect();
    let running = cards
        .iter()
        .filter(|card| {
            workspace
                .agents
                .live
                .get(*card)
                .is_some_and(|live| live.running())
        })
        .count();
    for card in &cards {
        workspace.command(card, AgentCommand::Stop);
    }
    stopped_message(running)
}

fn stopped_message(running: usize) -> String {
    match running {
        0 => "No agents were working.".to_string(),
        1 => "Stopped 1 agent.".to_string(),
        count => format!("Stopped {count} agents."),
    }
}

/// What to tell the researcher after "Resume all agents".
fn resume_message(outcome: &ResumeOutcome) -> String {
    let resumed = match outcome.resumed {
        0 if outcome.at_limit.is_empty() => {
            return "No stopped or ready agents to resume.".to_string();
        }
        0 => "No agents resumed.".to_string(),
        1 => "Resumed 1 agent.".to_string(),
        count => format!("Resumed {count} agents."),
    };
    if outcome.at_limit.is_empty() {
        return resumed;
    }
    let mut backends: Vec<AgentBackend> = outcome
        .at_limit
        .iter()
        .map(|(_, backend)| *backend)
        .collect();
    backends.sort_by_key(|backend| backend.label());
    backends.dedup();
    let names: Vec<&str> = backends.iter().map(|backend| backend.label()).collect();
    let waiting = match outcome.at_limit.len() {
        1 => "1 more waits".to_string(),
        count => format!("{count} more wait"),
    };
    let verb = if names.len() == 1 { "is" } else { "are" };
    format!(
        "{resumed} {waiting} because {} {verb} at the usage limit.",
        names.join(" and ")
    )
}

#[cfg(test)]
mod tests {
    use super::super::testing::project;
    use super::*;

    fn outcome(resumed: usize, at_limit: &[AgentBackend]) -> ResumeOutcome {
        ResumeOutcome {
            resumed,
            at_limit: at_limit
                .iter()
                .enumerate()
                .map(|(index, backend)| (format!("card-{index}"), *backend))
                .collect(),
        }
    }

    #[test]
    fn resuming_nothing_says_there_was_nothing_to_resume() {
        assert_eq!(
            resume_message(&outcome(0, &[])),
            "No stopped or ready agents to resume."
        );
    }

    #[test]
    fn resumed_agents_are_counted() {
        assert_eq!(resume_message(&outcome(1, &[])), "Resumed 1 agent.");
        assert_eq!(resume_message(&outcome(3, &[])), "Resumed 3 agents.");
    }

    #[test]
    fn agents_left_waiting_name_each_backend_at_its_limit_once() {
        let message = resume_message(&outcome(
            2,
            &[
                AgentBackend::Codex,
                AgentBackend::Claude,
                AgentBackend::Codex,
            ],
        ));
        assert_eq!(
            message,
            "Resumed 2 agents. 3 more wait because Claude and Codex are at the usage limit."
        );
        let message = resume_message(&outcome(0, &[AgentBackend::Claude]));
        assert_eq!(
            message,
            "No agents resumed. 1 more waits because Claude is at the usage limit."
        );
    }

    #[test]
    fn stopping_with_nothing_live_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = project(dir.path());
        assert_eq!(stop_all(&mut workspace), "No agents were working.");
        assert_eq!(stopped_message(1), "Stopped 1 agent.");
        assert_eq!(stopped_message(4), "Stopped 4 agents.");
    }

    #[test]
    fn about_names_the_version() {
        assert!(about().starts_with(&format!("rlab {}:", env!("CARGO_PKG_VERSION"))));
    }
}
