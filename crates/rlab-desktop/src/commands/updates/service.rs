//! The background side of updates: check at startup and every six hours, download a
//! newer version, and install it when the rules in `plan.rs` allow. Network and install
//! work runs here, on the async runtime or a blocking task; the workspace thread is only
//! asked how many agents are working and told to refresh the screens.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rlab_core::project::settings::UpdatePrefs;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Notify;

use super::endpoint::MANIFEST_URL;
use super::kind::{self, InstallKind, Os};
use super::plan::{self, Decision, Delivery, Trigger};
use super::state::{Phase, Release, State};
use super::view::Context;
use super::{install, store};
use crate::commands::settings::prefs as personal;
use crate::engine::Engine;

const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// How often a downloaded update looks again whether the agents have stopped.
const RETRY_INSTALL_EVERY: Duration = Duration::from_secs(30);
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Updates {
    state: Mutex<State>,
    wake: Notify,
    /// "Check now" was clicked: check even with automatic checks off.
    asked: AtomicBool,
    pub kind: InstallKind,
    pub os: Os,
    pub current: String,
    pub pubkey: String,
    /// `<app cache>/updates`.
    pub dir: PathBuf,
}

impl Updates {
    pub fn new(app: &AppHandle) -> Updates {
        let current = app.package_info().version.to_string();
        let dir = app
            .path()
            .app_cache_dir()
            .unwrap_or_else(|_| std::env::temp_dir().join("rlab"))
            .join("updates");
        let just_updated = store::take_installed(&dir, &current);
        store::prune(&dir, &current);
        Updates {
            state: Mutex::new(State::new(just_updated)),
            wake: Notify::new(),
            asked: AtomicBool::new(false),
            kind: kind::detect(&kind::gather()),
            os: Os::current(),
            current,
            pubkey: release_key(app),
            dir,
        }
    }

    pub fn snapshot(&self) -> State {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn with<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut state)
    }

    pub fn key(&self) -> Option<String> {
        self.kind.manifest_key(std::env::consts::ARCH)
    }

    /// Check as soon as the background task wakes, whatever the switches say.
    pub fn request_check(&self) {
        self.asked.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// Let the background task look again (a switch changed).
    pub fn nudge(&self) {
        self.wake.notify_one();
    }

    pub fn context(
        &self,
        prefs: UpdatePrefs,
        prefs_problem: Option<String>,
        working: u32,
    ) -> Context {
        Context {
            current_version: self.current.clone(),
            kind: self.kind,
            os: self.os,
            check: prefs.check,
            install_automatically: prefs.install_automatically,
            prefs_problem,
            working,
        }
    }
}

/// The public key in `tauri.conf.json` (`plugins.updater.pubkey`): one copy for Tauri's
/// updater and for rlab's own checks.
fn release_key(app: &AppHandle) -> String {
    let plugins = &app.config().plugins.0;
    let key = plugins
        .get("updater")
        .and_then(|updater| updater.get("pubkey"));
    key.and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The update switches, and why they could not be read (a damaged personal file).
pub fn read_prefs() -> (UpdatePrefs, Option<String>) {
    let Some(path) = rlab_core::project::settings::prefs_path() else {
        return (UpdatePrefs::default(), None);
    };
    match personal::read_from(&path) {
        Ok(prefs) => (prefs.updates, None),
        Err(problem) => (UpdatePrefs::default(), Some(problem)),
    }
}

pub fn start(app: AppHandle, updates: Arc<Updates>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let (prefs, _) = read_prefs();
            let asked = updates.asked.swap(false, Ordering::SeqCst);
            if prefs.check || asked {
                check(&app, &updates, prefs, asked).await;
            }
            if let Err(error) = install::run(&app, &updates, Trigger::Background).await {
                eprintln!("rlab: the update was not installed: {error}");
            }
            let wait = if waits_for_agents(&updates, prefs) {
                RETRY_INSTALL_EVERY
            } else {
                CHECK_EVERY
            };
            let _ = tokio::time::timeout(wait, updates.wake.notified()).await;
        }
    });
}

fn waits_for_agents(updates: &Updates, prefs: UpdatePrefs) -> bool {
    let ready = matches!(updates.snapshot().phase, Phase::Ready { .. });
    ready && prefs.install_automatically && updates.kind.delivery().installs_unasked()
}

async fn check(app: &AppHandle, updates: &Arc<Updates>, prefs: UpdatePrefs, asked: bool) {
    if !updates.with(State::begin_check) {
        return;
    }
    announce(app).await;
    let fetched = fetch_manifest().await;
    let key = updates.key();
    let now = unix_now();
    updates.with(|state| state.checked(fetched, &updates.current, key.as_deref(), now));
    announce(app).await;
    // Download right away when it will install by itself, or when the researcher asked.
    let automatic = prefs.install_automatically || asked;
    if automatic && updates.with(|state| state.needs_download()) {
        download(app, updates).await;
    }
}

async fn fetch_manifest() -> Result<String, String> {
    // The updater's HTTP client brings rustls without a crypto provider; it installs this
    // same one before its own requests.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .user_agent(concat!("rlab/", env!("CARGO_PKG_VERSION")))
        .timeout(FETCH_TIMEOUT)
        .build()
        .map_err(|err| format!("rlab could not start an update check: {err}"))?;
    let response = client
        .get(MANIFEST_URL)
        .send()
        .await
        .map_err(|err| format!("rlab could not reach the update server: {err}"))?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err("No update information was found (the server answered “not found”). Releases of a private repository cannot be checked.".into());
    }
    if !status.is_success() {
        return Err(format!("The update server answered {status}."));
    }
    response
        .text()
        .await
        .map_err(|err| format!("The update information could not be downloaded: {err}"))
}

/// Download this install's file for the release found, check its signature, and save it.
pub async fn download(app: &AppHandle, updates: &Arc<Updates>) {
    let Some(release) = updates.snapshot().release else {
        return;
    };
    updates.with(|state| state.downloading(0, None));
    announce(app).await;
    let saved = fetch_download(app, updates, &release).await;
    updates.with(|state| match saved {
        Ok(file) => state.downloaded(file),
        Err(message) => state.failed(message),
    });
    announce(app).await;
}

async fn fetch_download(
    app: &AppHandle,
    updates: &Arc<Updates>,
    release: &Release,
) -> Result<PathBuf, String> {
    let download = release
        .download
        .clone()
        .ok_or("This kind of install has nothing to download.")?;
    let update = tauri_update(app, updates, release)?;
    let bytes = update
        .download(progress_reporter(app, updates), || {})
        .await
        .map_err(|err| format!("The update could not be downloaded: {err}"))?;
    super::signature::verify(
        &bytes,
        &download.signature,
        &updates.pubkey,
        &release.version,
    )?;
    let name = download.file_name()?;
    let dir = store::version_dir(&updates.dir, &release.version);
    tauri::async_runtime::spawn_blocking(move || store::save_download(&dir, &name, &bytes))
        .await
        .map_err(|err| format!("Saving the update stopped unexpectedly: {err}"))?
}

/// Tauri's updater for this release, from the manifest already fetched (no new request).
pub fn tauri_update(
    app: &AppHandle,
    updates: &Updates,
    release: &Release,
) -> Result<Update, String> {
    let key = updates
        .key()
        .ok_or("This kind of install has nothing to download.")?;
    let endpoint = tauri::Url::parse(MANIFEST_URL).map_err(|err| err.to_string())?;
    let updater = app
        .updater_builder()
        .target(key)
        .endpoints(vec![endpoint])
        .and_then(|builder| builder.build())
        .map_err(|err| format!("rlab's updater could not start: {err}"))?;
    let manifest: serde_json::Value =
        serde_json::from_str(&release.manifest_json).map_err(|err| err.to_string())?;
    updater
        .restore_update(manifest)
        .map_err(|err| format!("The update could not be prepared: {err}"))?
        .ok_or_else(|| format!("rlab {} is not newer than this version.", release.version))
}

/// Download progress into the state, with the screens told at most twice a second.
fn progress_reporter(app: &AppHandle, updates: &Arc<Updates>) -> impl FnMut(usize, Option<u64>) {
    let app = app.clone();
    let updates = updates.clone();
    let mut received = 0u64;
    let mut told = Instant::now();
    move |chunk, total| {
        received += chunk as u64;
        updates.with(|state| state.downloading(received, total));
        if told.elapsed() >= Duration::from_millis(500) {
            told = Instant::now();
            let app = app.clone();
            tauri::async_runtime::spawn(async move { announce(&app).await });
        }
    }
}

/// How many agents are working; `None` when the workspace cannot say.
pub async fn working_agents(app: &AppHandle) -> Option<u32> {
    let engine = app.try_state::<Engine>()?;
    let working = engine
        .read(|workspace| workspace.agents.summary().0)
        .await
        .ok()?;
    Some(u32::try_from(working).unwrap_or(u32::MAX))
}

/// Tell every screen to read again.
pub async fn announce(app: &AppHandle) {
    if let Some(engine) = app.try_state::<Engine>() {
        let _ = engine.call(|_| ()).await;
    }
}

pub fn tell_installed(app: &AppHandle, version: &str) {
    let shown = app
        .notification()
        .builder()
        .title(format!("rlab {version} is installed"))
        .body("Restart rlab to use it. Nothing changes until then.")
        .show();
    if let Err(err) = shown {
        eprintln!("rlab: could not say the update is installed: {err}");
    }
}

/// Whether the decision lets an install go ahead; otherwise the words to show instead.
pub fn go_ahead(decision: Decision, delivery: Delivery) -> Result<(), String> {
    match decision {
        Decision::InstallNow => Ok(()),
        Decision::WaitForAgents { working } => Err(plan::waiting_words(working)),
        Decision::AskFirst => Err("Installing asks for your password; click Install when you are ready.".into()),
        Decision::LeaveToResearcher => Err("Automatic installs are off.".into()),
        Decision::OpenPage if delivery == Delivery::DownloadPage => {
            Err("This copy of rlab cannot update itself; download the new version from the release page.".into())
        }
        Decision::OpenPage => Err("Nothing to install.".into()),
    }
}

fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64())
        .unwrap_or_default()
}
