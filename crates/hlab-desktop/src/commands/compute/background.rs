//! Running the Compute tab's slow reads off every thread the screens wait on, and telling
//! the screens when something landed in the store.

use tauri::{AppHandle, Manager, State};

use super::store::{ReadJob, Store};
use crate::engine::Engine;

/// The store, created the first time the tab asks for it.
pub fn store(app: &AppHandle) -> State<'_, Store> {
    if app.try_state::<Store>().is_none() {
        app.manage(Store::default());
    }
    app.state::<Store>()
}

/// Have every screen fetch again. The engine announces a change after any job, so an
/// empty job is enough.
pub async fn notify(app: &AppHandle) {
    if let Err(err) = app.state::<Engine>().call(|_| ()).await {
        eprintln!("hlab: could not refresh the Compute tab: {err}");
    }
}

/// Start each read that is not already running, each on its own blocking task.
pub fn start(app: &AppHandle, jobs: Vec<ReadJob>) {
    let started: Vec<ReadJob> = {
        let store = store(app);
        let mut reads = store.lock();
        jobs.into_iter().filter(|job| reads.begin(job)).collect()
    };
    if started.is_empty() {
        return;
    }
    let announce = app.clone();
    tauri::async_runtime::spawn(async move { notify(&announce).await });
    for job in started {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let kept = job.clone();
            let outcome = tauri::async_runtime::spawn_blocking(move || job.run()).await;
            let due = {
                let store = store(&app);
                let mut reads = store.lock();
                match outcome {
                    Ok(outcome) => reads.finish(outcome),
                    Err(err) => {
                        eprintln!("hlab: a Compute read stopped: {err}");
                        reads.abandon(&kept);
                        Vec::new()
                    }
                }
            };
            start(&app, due);
            notify(&app).await;
        });
    }
}

/// Run `work` on a blocking task and wait for it.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("The task stopped unexpectedly: {err}"))?
}
