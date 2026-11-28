//! The workspace's own thread. `Workspace` holds agent processes and project state and is
//! changed in one place only: here. Commands send it a job and await the answer; agent
//! output wakes it; a one-second tick covers runs, checks and elapsed times. After anything
//! that may have changed what the screens show, it announces a new revision and the screens
//! fetch what they draw again.
//!
//! Slow work (ssh, git over the network, reading a cluster) must not run as a job: it would
//! stall every screen. Commands do that on a blocking task and only touch the workspace for
//! the quick parts.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use rlab_app::Waker;
use rlab_app::workspace::Workspace;
use serde::{Deserialize, Serialize};
use tauri_specta::Event;

type Job = Box<dyn FnOnce(&mut Workspace) + Send>;
type ReadJob = Box<dyn FnOnce(&Workspace) + Send>;

enum Message {
    /// Read workspace state without announcing a change to the screens.
    Read(ReadJob),
    /// Mutate workspace state (or explicitly announce a change) and notify the screens.
    Job(Job),
    /// Agent output arrived.
    Wake,
    /// Open another project in place of the current one.
    Open(PathBuf),
}

/// Sent to the window whenever the workspace may have changed.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
pub struct Changed {
    pub revision: u32,
}

/// How the engine tells the window about a new revision.
pub type Emit = Arc<dyn Fn(u32) + Send + Sync>;

pub fn emit_to(app: tauri::AppHandle) -> Emit {
    Arc::new(move |revision| {
        if let Err(err) = (Changed { revision }).emit(&app) {
            eprintln!("rlab: could not tell the window about a change: {err}");
        }
    })
}

pub struct Engine {
    messages: Sender<Message>,
}

const TICK: Duration = Duration::from_secs(1);

impl Engine {
    pub fn start(root: PathBuf, emit: Emit) -> Engine {
        let (messages, inbox) = mpsc::channel::<Message>();
        let wake = messages.clone();
        let waker: Waker = Arc::new(move || {
            let _ = wake.send(Message::Wake);
        });
        std::thread::Builder::new()
            .name("rlab-workspace".into())
            .spawn(move || {
                let mut workspace = Workspace::open(&root, waker.clone());
                let mut revision = 0u32;
                loop {
                    let changed = match inbox.recv_timeout(TICK) {
                        Ok(Message::Read(job)) => {
                            job(&workspace);
                            false
                        }
                        Ok(Message::Job(job)) => {
                            job(&mut workspace);
                            true
                        }
                        Ok(Message::Wake) => {
                            // Coalesce bursts of Wake notifications into one tick.
                            while let Ok(msg) = inbox.try_recv() {
                                match msg {
                                    Message::Wake => {}
                                    Message::Read(job) => job(&workspace),
                                    Message::Job(job) => job(&mut workspace),
                                    Message::Open(root) => {
                                        workspace = Workspace::open(&root, waker.clone());
                                    }
                                }
                            }
                            workspace.tick();
                            true
                        }
                        Ok(Message::Open(root)) => {
                            workspace = Workspace::open(&root, waker.clone());
                            true
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            let changed = workspace.tick();
                            let (working, _) = workspace.agents.summary();
                            changed || working > 0
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    };
                    if changed {
                        revision = revision.wrapping_add(1);
                        emit(revision);
                    }
                }
            })
            .expect("the workspace thread starts");
        Engine { messages }
    }

    /// Read from the workspace without announcing a change to the screens.
    pub async fn read<R: Send + 'static>(
        &self,
        job: impl FnOnce(&Workspace) -> R + Send + 'static,
    ) -> Result<R, String> {
        let (answer, reply) = tokio::sync::oneshot::channel();
        let job: ReadJob = Box::new(move |workspace| {
            let _ = answer.send(job(workspace));
        });
        self.messages
            .send(Message::Read(job))
            .map_err(|_| STOPPED.to_string())?;
        reply.await.map_err(|_| STOPPED.to_string())
    }

    /// Run `job` on the workspace, return its result, and announce a change.
    pub async fn call<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Workspace) -> R + Send + 'static,
    ) -> Result<R, String> {
        let (answer, reply) = tokio::sync::oneshot::channel();
        let job: Job = Box::new(move |workspace| {
            let _ = answer.send(job(workspace));
        });
        self.messages
            .send(Message::Job(job))
            .map_err(|_| STOPPED.to_string())?;
        reply.await.map_err(|_| STOPPED.to_string())
    }

    pub fn open(&self, root: PathBuf) -> Result<(), String> {
        self.messages
            .send(Message::Open(root))
            .map_err(|_| STOPPED.to_string())
    }
}

const STOPPED: &str = "the workspace thread has stopped";

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[test]
    fn jobs_run_on_the_workspace_and_announce_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = seen.clone();
        let engine = Engine::start(
            dir.path().to_path_buf(),
            Arc::new(move |revision| record.lock().unwrap().push(revision)),
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let root = runtime
            .block_on(engine.read(|workspace| workspace.root.clone()))
            .unwrap();
        assert_eq!(root, dir.path());
        assert!(
            seen.lock().unwrap().is_empty(),
            "reads must not emit Changed and cause a refresh loop"
        );
        let root = runtime
            .block_on(engine.call(|workspace| workspace.root.clone()))
            .unwrap();
        assert_eq!(root, dir.path());
        assert!(seen.lock().unwrap().contains(&1));
    }
}
