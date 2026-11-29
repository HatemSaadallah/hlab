//! Installing a downloaded update, the way each kind of install needs: Tauri's updater for
//! the macOS app, the Windows setup program and the AppImage; the tarball's install.sh for
//! ~/.local; pkexec and the package manager for .deb, .rpm and Arch packages.

use std::path::Path;
use std::sync::Arc;

use tauri::{AppHandle, Manager};

use super::kind::PackageManager;
use super::package::{self, Outcome};
use super::plan::{self, Decision, Delivery, Trigger};
use super::service::{self, Updates};
use super::state::{Phase, Release};
use super::{signature, store, tarball};

/// Install the update if the rules allow it now; returns what to tell the researcher.
pub async fn run(
    app: &AppHandle,
    updates: &Arc<Updates>,
    trigger: Trigger,
) -> Result<String, String> {
    let state = updates.snapshot();
    let Some(release) = state.release.clone() else {
        return Ok(String::new());
    };
    let ready = state.ready_file();
    let background = trigger == Trigger::Background;
    let background_ready = matches!(state.phase, Phase::Ready { .. });
    if background && !background_ready {
        return Ok(String::new());
    }
    let delivery = updates.kind.delivery();
    let (prefs, _) = service::read_prefs();
    let working = service::working_agents(app)
        .await
        .ok_or("rlab could not tell whether agents are working, so the update waits.")?;
    let decision = plan::decide(
        delivery,
        updates.os,
        prefs.install_automatically,
        working,
        trigger,
    );
    if background && decision != Decision::InstallNow {
        return Ok(String::new());
    }
    service::go_ahead(decision, delivery)?;
    let file = match ready {
        Some(file) => file,
        None => downloaded_now(app, updates).await?,
    };
    updates.with(|state| state.phase = Phase::Installing);
    service::announce(app).await;
    let (task_app, task_updates, task_release) = (app.clone(), updates.clone(), release.clone());
    let finished = tauri::async_runtime::spawn_blocking(move || {
        install_file(&task_app, &task_updates, &task_release, &file, false)
    })
    .await
    .map_err(|err| format!("The install stopped unexpectedly: {err}"))?;
    settle(app, updates, &release, finished, background).await
}

async fn downloaded_now(
    app: &AppHandle,
    updates: &Arc<Updates>,
) -> Result<std::path::PathBuf, String> {
    service::download(app, updates).await;
    let state = updates.snapshot();
    match (state.ready_file(), state.phase) {
        (Some(file), _) => Ok(file),
        (None, Phase::Failed { message }) => Err(message),
        (None, _) => Err("The update could not be downloaded.".into()),
    }
}

async fn settle(
    app: &AppHandle,
    updates: &Arc<Updates>,
    release: &Release,
    finished: Result<Phase, String>,
    background: bool,
) -> Result<String, String> {
    let result = match finished {
        Ok(Phase::Installed) => {
            updates.with(|state| state.phase = Phase::Installed);
            if background {
                service::tell_installed(app, &release.version);
            }
            Ok(format!(
                "rlab {} is installed. Restart rlab to use it.",
                release.version
            ))
        }
        Ok(phase) => {
            updates.with(|state| state.phase = phase);
            Ok("rlab could not install the package itself; run the command shown.".into())
        }
        Err(message) => {
            updates.with(|state| state.failed(message.clone()));
            Err(message)
        }
    };
    service::announce(app).await;
    result
}

/// Install `file` now (blocking). On Windows the setup program closes rlab, so this does
/// not return when it starts.
pub fn install_file(
    app: &AppHandle,
    updates: &Updates,
    release: &Release,
    file: &Path,
    quitting: bool,
) -> Result<Phase, String> {
    let signature = release
        .download
        .as_ref()
        .map(|download| download.signature.clone())
        .unwrap_or_default();
    // Written first: the Windows installer never comes back to say it ran.
    store::mark_installed(&updates.dir, &release.version)?;
    match updates.kind.delivery() {
        Delivery::Bundle => {
            let bytes = read(file)?;
            let update = service::tauri_update(app, updates, release)?;
            let update = update.restart_after_install(!quitting);
            update
                .install(bytes)
                .map_err(|err| format!("The update could not be installed: {err}"))?;
            Ok(Phase::Installed)
        }
        Delivery::UserTarball => {
            let staging = file.parent().unwrap_or(&updates.dir);
            let folder =
                tarball::prepare(file, &signature, &updates.pubkey, &release.version, staging)?;
            tarball::run_install(tarball::install_command(&folder))?;
            Ok(Phase::Installed)
        }
        Delivery::SystemPackage(manager) => {
            signature::verify(&read(file)?, &signature, &updates.pubkey, &release.version)?;
            Ok(after_pkexec(
                manager,
                file,
                package::install_with_pkexec(manager, file),
            ))
        }
        Delivery::DownloadPage => Err("This copy of rlab cannot update itself.".into()),
    }
}

fn after_pkexec(manager: PackageManager, file: &Path, outcome: Outcome) -> Phase {
    let reason = match outcome {
        Outcome::Installed => return Phase::Installed,
        Outcome::Refused => {
            "The password prompt was closed or refused, so nothing was installed.".to_string()
        }
        Outcome::NoPkexec => "This system has no pkexec to ask for your password.".to_string(),
        Outcome::Failed(message) => message,
    };
    Phase::Manual {
        file: file.to_path_buf(),
        command: package::manual_command(manager, file),
        reason,
    }
}

fn read(file: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(file).map_err(|err| {
        format!(
            "Cannot read the downloaded update {}: {err}",
            file.display()
        )
    })
}

/// rlab is quitting: install a downloaded update now when the rules allow it.
pub fn on_exit(app: &AppHandle) {
    let Some(updates) = app.try_state::<Arc<Updates>>() else {
        return;
    };
    let state = updates.snapshot();
    let (Phase::Ready { file }, Some(release)) = (state.phase, state.release) else {
        return;
    };
    let (prefs, _) = service::read_prefs();
    let delivery = updates.kind.delivery();
    let decision = plan::decide(
        delivery,
        updates.os,
        prefs.install_automatically,
        0,
        Trigger::Quitting,
    );
    if decision != Decision::InstallNow {
        return;
    }
    if let Err(err) = install_file(app, &updates, &release, &file, true) {
        eprintln!("rlab: the update was not installed on quit: {err}");
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_refused_or_impossible_password_prompt_leaves_the_command_to_paste() {
        let file = PathBuf::from("/c/rlab_0.4.0_amd64.deb");
        let refused = after_pkexec(PackageManager::Apt, &file, Outcome::Refused);
        let Phase::Manual {
            command,
            reason,
            file: kept,
        } = refused
        else {
            panic!("expected the manual command");
        };
        assert_eq!(command, "sudo apt install /c/rlab_0.4.0_amd64.deb");
        assert!(reason.contains("password prompt"), "{reason}");
        assert_eq!(kept, file);
        let missing = after_pkexec(PackageManager::Dnf, &file, Outcome::NoPkexec);
        assert!(matches!(missing, Phase::Manual { .. }));
        let done = after_pkexec(PackageManager::Pacman, &file, Outcome::Installed);
        assert_eq!(done, Phase::Installed);
    }

    #[test]
    fn only_install_now_lets_an_install_go_ahead() {
        assert!(service::go_ahead(Decision::InstallNow, Delivery::Bundle).is_ok());
        let waiting = service::go_ahead(Decision::WaitForAgents { working: 2 }, Delivery::Bundle);
        assert!(waiting.unwrap_err().contains("2 working agents"));
        let page = service::go_ahead(Decision::OpenPage, Delivery::DownloadPage);
        assert!(page.unwrap_err().contains("release page"));
        assert!(service::go_ahead(Decision::AskFirst, Delivery::Bundle).is_err());
    }
}
