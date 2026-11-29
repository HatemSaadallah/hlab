//! Automatic updates: the top-bar badge and Settings → Updates. Assay checks at startup
//! and every six hours, downloads a newer version in the background, and installs it when
//! no agent is working or when the researcher quits. How it installs depends on how this
//! copy was installed (`kind.rs`, `plan.rs`).

mod endpoint;
mod install;
mod kind;
mod manifest;
mod package;
mod plan;
mod service;
mod signature;
mod state;
mod store;
mod tarball;
mod version;
pub mod view;

use std::sync::Arc;

use rlab_core::project::settings::{self, UpdatePrefs};
use tauri::{AppHandle, State};

pub use install::on_exit;
pub use service::Updates;
use view::UpdateView;

/// Start checking for updates in the background.
pub fn start(app: &AppHandle) -> Arc<Updates> {
    let updates = Arc::new(Updates::new(app));
    service::start(app.clone(), updates.clone());
    updates
}

async fn current_view(app: &AppHandle, updates: &Updates) -> Result<UpdateView, String> {
    let working = service::working_agents(app).await.unwrap_or(0);
    let (prefs, problem) = tauri::async_runtime::spawn_blocking(service::read_prefs)
        .await
        .map_err(|err| format!("Reading the update settings stopped unexpectedly: {err}"))?;
    let context = updates.context(prefs, problem, working);
    Ok(view::build(&updates.snapshot(), &context))
}

#[tauri::command]
#[specta::specta]
pub async fn update_status(
    app: AppHandle,
    updates: State<'_, Arc<Updates>>,
) -> Result<UpdateView, String> {
    current_view(&app, &updates).await
}

/// Look for a new version now, even with automatic checks off.
#[tauri::command]
#[specta::specta]
pub async fn update_check_now(updates: State<'_, Arc<Updates>>) -> Result<(), String> {
    let state = updates.snapshot();
    if state.is_busy() {
        return Err("Assay is already checking or updating.".into());
    }
    if !state.can_check() {
        return Err("A new version is already downloaded; install it first.".into());
    }
    updates.request_check();
    Ok(())
}

/// Install the update now (downloading it first when needed).
#[tauri::command]
#[specta::specta]
pub async fn update_install(
    app: AppHandle,
    updates: State<'_, Arc<Updates>>,
) -> Result<String, String> {
    if updates.snapshot().is_busy() {
        return Err("Assay is already downloading or installing the update.".into());
    }
    let updates = updates.inner().clone();
    install::run(&app, &updates, plan::Trigger::Clicked).await
}

/// Restart into the installed version; refused while agents work.
#[tauri::command]
#[specta::specta]
pub async fn update_restart(
    app: AppHandle,
    updates: State<'_, Arc<Updates>>,
) -> Result<(), String> {
    if updates.snapshot().phase != state::Phase::Installed {
        return Err("There is no installed update to restart into.".into());
    }
    let working = service::working_agents(&app)
        .await
        .ok_or("Assay could not tell whether agents are working.")?;
    plan::restart_allowed(working)?;
    app.restart()
}

/// Save the two switches in the researcher's personal settings.
#[tauri::command]
#[specta::specta]
pub async fn update_save_prefs(
    app: AppHandle,
    updates: State<'_, Arc<Updates>>,
    check: bool,
    install_automatically: bool,
) -> Result<(), String> {
    let switches = UpdatePrefs {
        check,
        install_automatically,
    };
    let path =
        settings::prefs_path().ok_or("Assay cannot find your home folder to save settings in.")?;
    tauri::async_runtime::spawn_blocking(move || save_switches(&path, switches))
        .await
        .map_err(|err| format!("Saving the update settings stopped unexpectedly: {err}"))??;
    updates.nudge();
    service::announce(&app).await;
    Ok(())
}

fn save_switches(path: &std::path::Path, switches: UpdatePrefs) -> Result<(), String> {
    let mut prefs = crate::commands::settings::prefs::read_from(path)?;
    prefs.updates = switches;
    settings::save_prefs_to(path, &prefs).map_err(|err| err.to_string())
}

/// Hide "Updated to …" after the researcher has seen it.
#[tauri::command]
#[specta::specta]
pub async fn update_dismiss(
    app: AppHandle,
    updates: State<'_, Arc<Updates>>,
) -> Result<(), String> {
    updates.with(|state| state.just_updated = None);
    service::announce(&app).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_the_switches_keeps_the_other_personal_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.json");
        let earlier = settings::AgentPrefs {
            api_key_command: "pass show key".into(),
            ..settings::AgentPrefs::default()
        };
        settings::save_prefs_to(&path, &earlier).unwrap();
        let off = UpdatePrefs {
            check: false,
            install_automatically: false,
        };
        save_switches(&path, off).unwrap();
        let saved = settings::load_prefs_from(&path);
        assert_eq!(saved.updates, off);
        assert_eq!(saved.api_key_command, "pass show key");
    }

    #[test]
    fn a_damaged_personal_file_is_never_saved_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.json");
        std::fs::write(&path, "{\"api_key_command\": ").unwrap();
        assert!(save_switches(&path, UpdatePrefs::default()).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"api_key_command\": "
        );
    }

    /// The release key in tauri.conf.json is a minisign public key, and the updater
    /// refuses releases whose signature does not name their version.
    #[test]
    fn the_app_config_carries_a_readable_release_key() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json");
        let config: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let updater = &config["plugins"]["updater"];
        assert_eq!(updater["requireSignedVersion"], true);
        let key = updater["pubkey"].as_str().unwrap();
        let error = signature::verify(b"x", "", key, "0.4.0").unwrap_err();
        assert!(
            !error.contains("damaged"),
            "the key itself did not decode: {error}"
        );
    }

    /// `tauri build --config tauri.release.conf.json` merges the overlay into the app
    /// config (JSON merge patch). Tauri must accept the result, and the files it names must
    /// exist, or the release build fails only in CI.
    #[test]
    fn the_release_bundle_config_is_valid_for_tauri() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |name: &str| -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
        };
        let mut config = read("tauri.conf.json");
        merge_patch(&mut config, read("tauri.release.conf.json"));
        let parsed: tauri::utils::config::Config = serde_json::from_value(config).unwrap();
        assert_eq!(
            parsed.bundle.external_bin,
            Some(vec!["binaries/rlab".to_string()])
        );
        let nsis = parsed.bundle.windows.nsis.unwrap();
        let hooks = dir.join(nsis.installer_hooks.unwrap());
        assert!(hooks.is_file(), "{} is missing", hooks.display());
    }

    fn merge_patch(target: &mut serde_json::Value, patch: serde_json::Value) {
        let serde_json::Value::Object(patch) = patch else {
            *target = patch;
            return;
        };
        if !target.is_object() {
            *target = serde_json::json!({});
        }
        let object = target.as_object_mut().unwrap();
        for (key, value) in patch {
            if value.is_null() {
                object.remove(&key);
            } else {
                merge_patch(object.entry(key).or_insert(serde_json::Value::Null), value);
            }
        }
    }
}
