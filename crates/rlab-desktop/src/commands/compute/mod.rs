//! Compute tab (§18): every place work can run, what it can do right now, and the
//! researcher's limits, jobs and files there. Targets come from the personal and project
//! targets files (re-read on every fetch, so edits made elsewhere show at once); every
//! slow read runs on a blocking task and lands in [`store::Store`].

mod background;
mod catalog;
mod cluster;
mod files;
mod form;
mod hf;
mod hubs;
mod jobs;
mod plan;
mod read;
pub mod running;
mod store;
mod view;
mod vpn;
mod words;

#[cfg(test)]
mod fixtures;

use std::path::PathBuf;
use std::time::Duration;

use rlab_core::runs::targets::Target;
use rlab_core::runs::vpn::{self as core_vpn, Vpn};
use tauri::{AppHandle, State};

use self::background::{blocking, notify, start, store};
use self::catalog::{Catalog, Files, Item};
use self::store::{Outcome, VpnLoad};
use self::view::{CardRef, ComputeOverview, Context};
use self::words::say;
use crate::engine::Engine;

pub use self::files::{FileEntry, FilePreview};
pub use self::form::{Saved, TargetForm};

/// The open project and its targets, read fresh.
struct Here {
    root: PathBuf,
    files: Files,
    catalog: Catalog,
    cards: Vec<CardRef>,
}

async fn here(engine: &Engine) -> Result<Here, String> {
    let (root, cards) = engine
        .read(|workspace| {
            let cards = workspace.project.as_ref().map_or_else(Vec::new, |project| {
                project
                    .cards
                    .iter()
                    .map(|card| CardRef {
                        id: card.meta.id.clone(),
                        title: card.meta.title.clone(),
                    })
                    .collect()
            });
            (workspace.root.clone(), cards)
        })
        .await?;
    let files = Files::for_project(&root);
    let catalog = Catalog::read(&files);
    Ok(Here {
        root,
        files,
        catalog,
        cards,
    })
}

impl Here {
    fn target(&self, name: &str) -> Result<Target, String> {
        self.catalog
            .get(name)
            .cloned()
            .ok_or_else(|| format!("{name} is no longer in your targets files."))
    }
}

fn item(key: &str) -> Result<Item, String> {
    Item::parse(key).ok_or_else(|| format!("There is no compute item called {key}."))
}

/// The list, the selected item's detail, and what has been read so far.
#[tauri::command]
#[specta::specta]
pub async fn compute_overview(
    app: AppHandle,
    engine: State<'_, Engine>,
) -> Result<ComputeOverview, String> {
    let here = here(&engine).await?;
    // Whatever shows (the first item after a remove, a target whose settings changed, a
    // newly opened project) gets read, so nothing waits on a read that never started.
    let due = {
        let store = store(&app);
        let mut reads = store.lock();
        reads.use_root(&here.root);
        store::due(&reads, &here.catalog, &here.root)
    };
    start(&app, due);
    let store = store(&app);
    let reads = store.lock();
    let context = Context {
        catalog: &here.catalog,
        reads: &reads,
        files: &here.files,
        cards: &here.cards,
    };
    Ok(view::overview(&context))
}

/// Show `key` (or what was shown last) and start reading what it needs and was never read.
#[tauri::command]
#[specta::specta]
pub async fn compute_select(
    app: AppHandle,
    engine: State<'_, Engine>,
    key: Option<String>,
) -> Result<(), String> {
    let here = here(&engine).await?;
    let jobs = {
        let store = store(&app);
        let mut reads = store.lock();
        reads.use_root(&here.root);
        reads.opened = true;
        if let Some(item) = key.as_deref().and_then(Item::parse) {
            reads.selected = Some(item);
        }
        store::due(&reads, &here.catalog, &here.root)
    };
    start(&app, jobs);
    Ok(())
}

/// Read `key` again: a target's VPN and cluster or server, this computer, or a hub.
#[tauri::command]
#[specta::specta]
pub async fn compute_refresh(
    app: AppHandle,
    engine: State<'_, Engine>,
    key: String,
) -> Result<(), String> {
    let here = here(&engine).await?;
    start(
        &app,
        store::refresh(&here.catalog, &item(&key)?, &here.root),
    );
    Ok(())
}

/// Check a target's VPN again (and whether the host answers directly without it).
#[tauri::command]
#[specta::specta]
pub async fn compute_check_vpn(
    app: AppHandle,
    engine: State<'_, Engine>,
    name: String,
) -> Result<(), String> {
    let here = here(&engine).await?;
    let target = here.target(&name)?;
    if let Some(vpn) = target.vpn.clone() {
        start(
            &app,
            vec![store::ReadJob::Vpn {
                name,
                target: Box::new(target),
                vpn,
            }],
        );
    }
    Ok(())
}

/// How long Connect VPN waits for the client before handing the screen back. A client
/// waiting for a sign-in in the browser keeps going, and its result still lands.
const CONNECT_WAIT: Duration = Duration::from_secs(120);

/// Connect a target's VPN with its client, then read the target.
#[tauri::command]
#[specta::specta]
pub async fn compute_connect_vpn(
    app: AppHandle,
    engine: State<'_, Engine>,
    name: String,
) -> Result<String, String> {
    let here = here(&engine).await?;
    let target = here.target(&name)?;
    let vpn = target
        .vpn
        .clone()
        .ok_or_else(|| format!("{name} has no VPN set."))?;
    store(&app).lock().set_vpn(&name, &vpn, VpnLoad::Connecting);
    notify(&app).await;
    let client = vpn.client.label();
    let connecting = connect_vpn(app.clone(), name.clone(), target, vpn);
    let connecting = tauri::async_runtime::spawn(connecting);
    let Ok(joined) = tokio::time::timeout(CONNECT_WAIT, connecting).await else {
        store(&app).lock().stop_waiting_for_vpn(&name);
        notify(&app).await;
        return Err(format!(
            "{client} has not finished connecting. If it asked you to sign in, finish there, then press Check again."
        ));
    };
    let connected = joined.map_err(|err| format!("The task stopped unexpectedly: {err}"))??;
    match connected {
        Ok(_) => {
            let target = Item::Target(name.clone());
            start(&app, store::refresh(&here.catalog, &target, &here.root));
            Ok(format!("VPN connected. Reading {name} now."))
        }
        Err(err) => Err(say(&err)),
    }
}

/// Run the VPN client and record what state it left the VPN in.
async fn connect_vpn(
    app: AppHandle,
    name: String,
    target: Target,
    vpn: Vpn,
) -> Result<rlab_core::Result<String>, String> {
    let client = vpn.clone();
    let (connected, state) =
        blocking(move || Ok((client.connect(), client.state_for(&target)))).await?;
    let waiting = store(&app).lock().finish(Outcome::Vpn { name, vpn, state });
    start(&app, waiting);
    notify(&app).await;
    Ok(connected)
}

/// The add or edit form, filled in.
#[tauri::command]
#[specta::specta]
pub async fn compute_target_form(
    engine: State<'_, Engine>,
    name: Option<String>,
) -> Result<TargetForm, String> {
    let here = here(&engine).await?;
    form::form_for(&here.catalog, name.as_deref())
}

/// Save the form and show the saved target.
#[tauri::command]
#[specta::specta]
pub async fn compute_save_target(
    app: AppHandle,
    engine: State<'_, Engine>,
    form: TargetForm,
) -> Result<Saved, String> {
    let here = here(&engine).await?;
    let saved = form::save(&here.files, &here.catalog, &form)?;
    let catalog = Catalog::read(&here.files);
    let jobs = {
        let store = store(&app);
        let mut reads = store.lock();
        reads.selected = Item::parse(&saved.key);
        store::due(&reads, &catalog, &here.root)
    };
    start(&app, jobs);
    notify(&app).await;
    Ok(saved)
}

#[tauri::command]
#[specta::specta]
pub async fn compute_remove_target(
    app: AppHandle,
    engine: State<'_, Engine>,
    name: String,
) -> Result<String, String> {
    let here = here(&engine).await?;
    let message = form::remove(&here.files, &here.catalog, &name)?;
    {
        let store = store(&app);
        let mut reads = store.lock();
        reads.forget(&name);
        reads.selected = None;
    }
    notify(&app).await;
    Ok(message)
}

/// Reach the form's SSH login, after checking the VPN it names.
#[tauri::command]
#[specta::specta]
pub async fn compute_test_connection(form: TargetForm) -> Result<String, String> {
    let target = form::target_of(&form, None).map_err(|err| {
        if form.host.trim().is_empty() {
            "Enter the SSH login first.".to_string()
        } else {
            err
        }
    })?;
    let name = Some(form.name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "This connection".to_string());
    blocking(move || {
        core_vpn::require(&name, &target).map_err(|err| say(&err))?;
        let host = target.host.clone().unwrap_or_default();
        let answer = rlab_core::compute::ssh(&host, "hostname").map_err(|err| say(&err))?;
        Ok(format!("Connected: {}", answer.trim()))
    })
    .await
}

/// Cancel one of the account's Slurm jobs, then read the cluster again.
#[tauri::command]
#[specta::specta]
pub async fn compute_cancel_job(
    app: AppHandle,
    engine: State<'_, Engine>,
    name: String,
    job_id: String,
) -> Result<String, String> {
    let here = here(&engine).await?;
    let target = here.target(&name)?;
    let (who, job) = (name.clone(), job_id.clone());
    blocking(move || {
        core_vpn::require(&who, &target).map_err(|err| say(&err))?;
        let host = target.host(&who).map_err(|err| say(&err))?;
        rlab_core::compute::files::cancel_job(host, &job).map_err(|err| say(&err))
    })
    .await?;
    start(
        &app,
        store::refresh(&here.catalog, &Item::Target(name), &here.root),
    );
    Ok(format!("Cancelled job {job_id}."))
}

/// A folder below the target's work folder.
#[tauri::command]
#[specta::specta]
pub async fn compute_list_files(
    engine: State<'_, Engine>,
    name: String,
    path: Vec<String>,
) -> Result<Vec<FileEntry>, String> {
    let target = here(&engine).await?.target(&name)?;
    blocking(move || files::list(&name, &target, &path)).await
}

/// The last lines of a file below the target's work folder.
#[tauri::command]
#[specta::specta]
pub async fn compute_tail_file(
    engine: State<'_, Engine>,
    name: String,
    path: Vec<String>,
) -> Result<FilePreview, String> {
    let target = here(&engine).await?.target(&name)?;
    blocking(move || files::tail(&name, &target, &path)).await
}

/// Save the Hugging Face spending rules.
#[tauri::command]
#[specta::specta]
pub async fn hf_save_rules(
    app: AppHandle,
    default_flavor: String,
    ask_above_usd: f64,
    stop_at_usd: f64,
) -> Result<(), String> {
    let rules = rlab_core::project::settings::HfRules {
        default_flavor,
        ask_above_usd,
        stop_at_usd,
    };
    blocking(move || hf::save_rules(rules)).await?;
    notify(&app).await;
    Ok(())
}

/// Cancel one of the account's Hugging Face jobs, then read the account again.
#[tauri::command]
#[specta::specta]
pub async fn hf_cancel_job(
    app: AppHandle,
    namespace: String,
    job_id: String,
) -> Result<(), String> {
    blocking(move || hf::cancel(&namespace, &job_id)).await?;
    start(&app, vec![store::ReadJob::HuggingFace]);
    Ok(())
}
