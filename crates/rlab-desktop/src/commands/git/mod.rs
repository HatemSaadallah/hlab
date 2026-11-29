//! Git tab (docs/ui-inventory.md §17). Every git and gh call runs on a blocking task: the
//! workspace thread is asked only for the project folder (and, to hand the commit to the
//! lead, to message it). Actions that change the repository take one shared slot, so only
//! one runs at a time and the screen shows which.

mod account;
mod changes;
mod diff;
mod flight;
mod fresh;
mod names;
mod plain;
#[cfg(test)]
mod testing;
mod view;
mod work;

use std::path::{Path, PathBuf};

use rlab_app::agents::{AgentCommand, LEAD_ID};
use rlab_core::git::{self, github};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use self::account::{AccountView, GITHUB, SignInCode};
use self::diff::DiffView;
use self::flight::GitAction;
use self::view::GitOverview;
use crate::engine::Engine;

/// What the lead is asked when the researcher wants it to write the commit message.
const LEAD_COMMIT_REQUEST: &str = "Look at the project's uncommitted changes (git status and \
git diff), group them sensibly, and commit them with commit_and_push using messages that say \
what changed and why. Leave out anything that looks unfinished, and do not push unless I ask.";

/// Repositories offered when connecting an existing one.
const REPOS_LISTED: usize = 30;

async fn project_root(engine: &Engine) -> Result<PathBuf, String> {
    engine.read(|workspace| workspace.root.clone()).await
}

async fn off_engine<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("The git task stopped unexpectedly: {err}"))
}

/// Any job makes the engine announce a change, so this one, though it does nothing, has
/// every screen that shows git state fetch it again.
async fn announce(engine: &Engine) {
    // A stopped engine has no screens left to tell.
    let _ = engine.call(|_| ()).await;
}

/// Run `work` in the project folder holding the git slot. A network action announces
/// itself first, so the screens show that it is running.
async fn exclusive<T: Send + 'static>(
    engine: &Engine,
    action: GitAction,
    network: bool,
    work: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let held = flight::begin(action)?;
    let root = project_root(engine).await?;
    if network {
        announce(engine).await;
    }
    let outcome = off_engine(move || {
        let outcome = work(&root);
        drop(held);
        outcome
    })
    .await?;
    announce(engine).await;
    outcome
}

#[tauri::command]
#[specta::specta]
pub async fn git_overview(engine: State<'_, Engine>) -> Result<GitOverview, String> {
    let root = project_root(&engine).await?;
    off_engine(move || fresh::OVERVIEW.read(&root, flight::busy())).await?
}

/// One changed file's diff.
#[tauri::command]
#[specta::specta]
pub async fn git_diff(engine: State<'_, Engine>, path: String) -> Result<DiffView, String> {
    let root = project_root(&engine).await?;
    off_engine(move || {
        let status = git::status(&root).map_err(plain::from_error)?;
        let change = status
            .changes
            .into_iter()
            .find(|change| change.path == path)
            .ok_or_else(|| format!("{path} has no changes any more."))?;
        diff::read(&root, &change)
    })
    .await?
}

#[tauri::command]
#[specta::specta]
pub async fn git_init(engine: State<'_, Engine>) -> Result<String, String> {
    exclusive(&engine, GitAction::Init, false, work::init).await
}

#[tauri::command]
#[specta::specta]
pub async fn git_stage(engine: State<'_, Engine>, paths: Vec<String>) -> Result<(), String> {
    exclusive(&engine, GitAction::Stage, false, move |root| {
        work::stage(root, &paths)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_unstage(engine: State<'_, Engine>, paths: Vec<String>) -> Result<(), String> {
    exclusive(&engine, GitAction::Unstage, false, move |root| {
        work::unstage(root, &paths)
    })
    .await
}

/// Throw away a file's changes, or delete it when it is new. The screen asks first.
#[tauri::command]
#[specta::specta]
pub async fn git_discard(engine: State<'_, Engine>, path: String) -> Result<String, String> {
    exclusive(&engine, GitAction::Discard, false, move |root| {
        work::discard(root, &path)
    })
    .await
}

/// Commit what is staged (or everything when nothing is), then sync when asked.
#[tauri::command]
#[specta::specta]
pub async fn git_commit(
    engine: State<'_, Engine>,
    message: String,
    sync: bool,
) -> Result<String, String> {
    if sync {
        return exclusive(&engine, GitAction::CommitAndSync, true, move |root| {
            work::commit_and_sync(root, &message)
        })
        .await;
    }
    exclusive(&engine, GitAction::Commit, false, move |root| {
        work::commit(root, &message).map(|(_, note)| note)
    })
    .await
}

fn lead_command(lead_running: bool) -> AgentCommand {
    if lead_running {
        AgentCommand::Send(LEAD_COMMIT_REQUEST.to_string())
    } else {
        AgentCommand::StartWith(LEAD_COMMIT_REQUEST.to_string())
    }
}

/// Hand the commit to the project lead, which reads the diff and writes the messages.
#[tauri::command]
#[specta::specta]
pub async fn git_ask_lead_to_commit(engine: State<'_, Engine>) -> Result<String, String> {
    engine
        .call(|workspace| {
            let running = workspace
                .agents
                .live
                .get(LEAD_ID)
                .is_some_and(|live| live.running());
            workspace.command(LEAD_ID, lead_command(running));
        })
        .await?;
    Ok("Asked the lead to write the commit; follow it in the project chat.".to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn git_sync(engine: State<'_, Engine>) -> Result<String, String> {
    exclusive(&engine, GitAction::Sync, true, work::sync).await
}

#[tauri::command]
#[specta::specta]
pub async fn git_pull(engine: State<'_, Engine>) -> Result<String, String> {
    exclusive(&engine, GitAction::Pull, true, work::pull).await
}

#[tauri::command]
#[specta::specta]
pub async fn git_push(engine: State<'_, Engine>) -> Result<String, String> {
    exclusive(&engine, GitAction::Push, true, work::push).await
}

#[tauri::command]
#[specta::specta]
pub async fn git_fetch(engine: State<'_, Engine>) -> Result<String, String> {
    exclusive(&engine, GitAction::Fetch, true, work::fetch).await
}

/// Point `origin` at another URL.
#[tauri::command]
#[specta::specta]
pub async fn git_change_remote(engine: State<'_, Engine>, url: String) -> Result<String, String> {
    exclusive(&engine, GitAction::SetRemote, false, move |root| {
        work::change_remote(root, &url)
    })
    .await
}

/// Connect a project that has no remote to an existing repository.
#[tauri::command]
#[specta::specta]
pub async fn git_connect(engine: State<'_, Engine>, url: String) -> Result<String, String> {
    exclusive(&engine, GitAction::SetRemote, false, move |root| {
        work::connect(root, &url)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_remove_remote(engine: State<'_, Engine>) -> Result<String, String> {
    exclusive(&engine, GitAction::RemoveRemote, false, work::remove_remote).await
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoChoice {
    pub name_with_owner: String,
    pub is_private: bool,
    /// What the project's `origin` is set to when this one is picked.
    pub remote_url: String,
}

/// The researcher's most recently updated GitHub repositories.
#[tauri::command]
#[specta::specta]
pub async fn git_repositories() -> Result<Vec<RepoChoice>, String> {
    let repos = off_engine(|| github::repositories(REPOS_LISTED))
        .await?
        .map_err(plain::from_error)?;
    Ok(repos
        .iter()
        .map(|repo| RepoChoice {
            name_with_owner: repo.name_with_owner.clone(),
            is_private: repo.is_private,
            remote_url: work::clone_url(repo),
        })
        .collect())
}

/// Why GitHub would refuse this name for a new repository, if it would.
#[tauri::command]
#[specta::specta]
pub async fn git_check_repo_name(name: String) -> Result<Option<String>, String> {
    Ok(names::repo_name_problem(&name))
}

/// Create a GitHub repository, make it `origin` and push.
#[tauri::command]
#[specta::specta]
pub async fn git_publish(
    engine: State<'_, Engine>,
    name: String,
    visible_to_all: bool,
) -> Result<String, String> {
    exclusive(&engine, GitAction::Publish, true, move |root| {
        work::publish(root, &name, visible_to_all)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn git_save_automation(
    engine: State<'_, Engine>,
    auto_commit: bool,
    auto_push: bool,
) -> Result<String, String> {
    exclusive(&engine, GitAction::SaveAutomation, false, move |root| {
        work::save_automation(root, auto_commit, auto_push)
    })
    .await
}

/// Who is signed in to GitHub, read once and kept; `refresh` reads it again.
#[tauri::command]
#[specta::specta]
pub async fn git_account(refresh: bool) -> Result<AccountView, String> {
    off_engine(move || GITHUB.view(refresh, github::account)).await
}

/// Start signing in with the browser: returns the one-time code for the researcher to
/// enter, and waits in the background until they have.
#[tauri::command]
#[specta::specta]
pub async fn git_start_sign_in(
    app: AppHandle,
    engine: State<'_, Engine>,
) -> Result<SignInCode, String> {
    GITHUB.begin_sign_in()?;
    announce(&engine).await;
    let sign_in = match off_engine(github::start_sign_in).await? {
        Ok(sign_in) => sign_in,
        Err(err) => {
            GITHUB.abandon_sign_in();
            announce(&engine).await;
            return Err(plain::from_error(err));
        }
    };
    let code = SignInCode {
        code: sign_in.code.clone(),
        device_url: github::DEVICE_URL.to_string(),
    };
    let Some(cancel) = GITHUB.show_code(&code.code) else {
        sign_in.cancel();
        return Err("Sign-in cancelled.".to_string());
    };
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(outcome) = account::wait_for(sign_in, &cancel) {
            GITHUB.finish_sign_in(outcome);
        }
        let engine = app.state::<Engine>();
        tauri::async_runtime::block_on(announce(&engine));
    });
    announce(&engine).await;
    Ok(code)
}

#[tauri::command]
#[specta::specta]
pub async fn git_cancel_sign_in(engine: State<'_, Engine>) -> Result<(), String> {
    GITHUB.cancel_sign_in();
    announce(&engine).await;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn git_sign_out(engine: State<'_, Engine>, login: String) -> Result<String, String> {
    let outcome = exclusive(&engine, GitAction::SignOut, true, move |_| {
        work::sign_out(&login)
    })
    .await;
    GITHUB.forget();
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lead_is_messaged_when_running_and_started_with_the_request_otherwise() {
        assert!(
            matches!(lead_command(true), AgentCommand::Send(text) if text == LEAD_COMMIT_REQUEST)
        );
        assert!(
            matches!(lead_command(false), AgentCommand::StartWith(text) if text == LEAD_COMMIT_REQUEST)
        );
    }
}
